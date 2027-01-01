//! The read checks: one small program for each of a program's reads. It runs on the command layer, whose bridge shows what
//! the read is charged, and in the host, as a script of the solver's own that the host checks, activates and runs in the
//! runtime's process.
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use c600_check::{Grant, Policy};
use c600_digest::{hex, sha256, sha256_hex};
use c600_ir::QTy;
use c600_kernel::json::{self, Value};
use c600_module::{resolve, Entry, Files, HostPolicy, Identity, Manifest, Modules};
use c600_run::interp::{load, Host, Options, Request, RowTariff, Sink};
use c600_run::meter::{Amounts, Outcome};
use c600_run::provenance::{self, Author, Profile};
use c600_run::step::Operation;
use c600_run::value::Value as RunValue;
use c600_tools::tool::{checker, contract, lower_source};

use crate::judge::{Verdict, AS_STATED};
use crate::stand::{at, text, word, Broken, Stand};
use crate::worker::{Worker, END};

const MODULE: &str = "reader";
const ENTRY: &str = "go";
const WIDE: Amounts = Amounts { steps: 1 << 30, kernel_cost: 1 << 40, memory: 1 << 34, output: 1 << 30 };
const NOT_GRANTED: &str = "LG3:capability.not_granted";

/// The bridge of a run, and what it charges for the run's reads.
struct Priced<'a> {
    bridge: &'a mut dyn Host,
    charged: Vec<u128>,
}

impl Host for Priced<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        let tariff = self.bridge.tariff(request)?;
        self.charged.push(tariff.kernel_cost);
        Ok(tariff)
    }

    fn perform(&mut self, request: &Request) -> Result<RunValue, &'static str> {
        self.bridge.perform(request)
    }

    fn sink(&mut self, to: &Sink, value: &RunValue, bytes: &[u8], at: Option<&Operation>) -> Result<(), &'static str> {
        self.bridge.sink(to, value, bytes, at)
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        self.bridge.declared(request)
    }
}

/// How the program ended on the command layer.
pub struct Ran {
    /// Empty, or the code that the run stopped with.
    pub code: String,
    pub charged: Vec<u128>,
}

/// Runs `source` over `bridge`; `menu` is the run's menu alphabet with Jumble on.
pub fn run(source: &str, bridge: &mut dyn Host, menu: Option<&c600_run::menu::MenuAlphabet>) -> Result<Ran, String> {
    let program = lower_source(source).map_err(|why| format!("the program does not lower: {why}"))?;
    let loaded = load(&program).map_err(|why| format!("the program does not load: {why:?}"))?;
    let mut priced = Priced { bridge, charged: Vec::new() };
    let options = Options { menu, ..Options::new(WIDE) };
    let run = loaded.run(MODULE, ENTRY, Vec::new(), &mut priced, &options);
    let summary = run.map_err(|why| format!("the program does not start: {why:?}"))?.summary;
    let code = if summary.outcome == Outcome::Completed { "" } else { summary.code.unwrap_or("no code") };
    Ok(Ran { code: code.to_owned(), charged: priced.charged })
}

/// The program that makes one read and gives its answer.
fn source(read: &str, answer: &str, argument: &str) -> String {
    let argument = if argument.is_empty() { String::new() } else { format!(", {argument}") };
    format!(
        "edition \"6cs-1\";\nmodule {MODULE} requires [];\n\nexport command {ENTRY}() -> {answer} effects [snapshot] {{\n    \
         return read_snapshot<{answer}>(\"{read}\"{argument});\n}}\n"
    )
}

/// The program as the editor hands it over after its own check, for the solve that `known` describes.
fn bundle(source: &str, known: &Value) -> Result<Value, String> {
    let identity = provenance::parse(at(known, "identity").canonical().as_bytes()).ok_or("the solve's identity")?;
    let identity = Identity::from_json(&identity).map_err(|why| format!("the solve's identity: {}", why.detail))?;
    let manifest = Manifest {
        module: MODULE.into(),
        edition: "6cs-1".into(),
        source: sha256(source.as_bytes()),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![identity.clone()],
    };
    let (manifest, files) = (manifest.bytes(), Files::new().with("src/root.6cs", source.as_bytes()));
    let refused = |why: c600_module::Refusal| format!("{}: {}", why.code, why.detail);
    let lock = resolve(&manifest, &files).map_err(refused)?.bytes();
    let entry = Entry {
        module: MODULE.into(),
        function: ENTRY.into(),
        author: Author::Own,
        profile: Profile::Solving,
        grant: Grant::none(),
        policy: Policy::interim(),
    };
    let modules = Modules::new(identity, contract(), checker(), Grant::none()).with_policy(Some(HostPolicy::v1()));
    let checked = modules.check(&manifest, &lock, &files, &[entry]).map_err(refused)?;
    let read = |bytes: Vec<u8>| text(&String::from_utf8(bytes).expect("UTF-8"));
    Ok(json::object([
        ("module", text(MODULE)),
        ("entries", Value::Array(vec![text(ENTRY)])),
        ("author", text("own")),
        ("closure", text(&hex(&checked.digest))),
        ("file", text("src/root.6cs")),
        ("manifest", read(manifest)),
        ("lock", read(lock)),
        ("text", text(source)),
    ]))
}

/// Activates the program in the host, runs it and gives its end: the status and the code.
fn play(stand: &Stand, source: &str) -> Result<(String, String), String> {
    let told = |what: &'static str| move |Broken(code, why): Broken| format!("{what}: {code}, {why}");
    let known = stand.typed(&sha256_hex(source.as_bytes())).map_err(told("the document"))?;
    stand.activate(&bundle(source, &known)?).map_err(told("the activation"))?;
    stand.list(MODULE, ENTRY, "Read").map_err(told("the row"))?;
    let row = format!("tool.{MODULE}.{ENTRY}");
    let (answer, _) = stand.send(&row, &json::object([])).map_err(told("the run"))?;
    let job = at(&answer, "job");
    let since = Instant::now();
    loop {
        let run = at(&stand.program_result().map_err(told("the run's result"))?, "run");
        let status = word(&run, "status");
        if run.get("job") == Some(&job) && status != "running" {
            return Ok((status, word(&run, "code")));
        }
        if since.elapsed() > END {
            return Err(format!("the run did not end in {} s", END.as_secs()));
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

impl Worker {
    /// One check of one read, with each argument that the samples give for it.
    pub fn read(&mut self, entry: &Value, read: &str, check: &str) -> Result<Verdict, String> {
        let sample = at(entry, "sample");
        let arguments = match at(&sample, if check == "argument" { "malformed" } else { "argument" }) {
            Value::Array(arguments) => arguments,
            Value::Null => return Err(format!("no value for the read `{read}`")),
            argument => vec![argument],
        };
        let mut told: Vec<String> = Vec::new();
        for argument in &arguments {
            let argument = argument.as_str().unwrap_or_default();
            let source = source(read, &word(entry, "answer"), argument);
            let mut verdict = self.program(entry, check, &source, &sample)?;
            if arguments.len() > 1 {
                verdict.reason = format!("{argument}: {}", verdict.reason);
            }
            if verdict.result != AS_STATED {
                return Ok(verdict);
            }
            told.push(verdict.reason);
        }
        Ok(Verdict::when(true, told.join("; ")))
    }

    fn program(&mut self, entry: &Value, check: &str, source: &str, sample: &Value) -> Result<Verdict, String> {
        let codes = at(entry, "codes");
        let stated = |words: &str| {
            let codes = codes.as_array().unwrap_or_default().iter().filter_map(Value::as_str);
            codes.into_iter().any(|code| words.contains(code))
        };
        let context = word(entry, "place");
        // The other puzzle's bridge does not know the read; the host is what tells the two apart.
        let ran = if check.starts_with("needs-") { None } else { Some(self.bench(&context).program(source)?) };
        let open = self.enter(&context, &[])?;
        let played = play(&open.stand, source);
        self.exit(open, false);
        let script = match &played {
            Ok((status, code)) if code.is_empty() => format!("a script in the host: {status}"),
            Ok((status, code)) => format!("a script in the host: {status} with {code}"),
            Err(why) => format!("a script in the host: {why}"),
        };
        // The policy gives some reads, which the samples name, to no script of the solver's. The programs that ship get them,
        // over the same bridge.
        let closed = matches!(&played, Err(why) if why.contains(NOT_GRANTED));
        if closed != (at(sample, "shipped") == Value::Bool(true)) {
            let whose = if closed { "every script" } else { "only a program that ships" };
            return Ok(Verdict::when(false, format!("stated that {whose} gets it; {script}")));
        }
        let Some(ran) = ran else {
            if closed {
                return Err(
                    "only a program that ships gets this read (OV-5), and it does not run in the other mode".into()
                );
            }
            return Ok(Verdict::when(matches!(&played, Ok((_, code)) if stated(code)), script));
        };
        let charged = ran.charged.iter().map(u128::to_string).collect::<Vec<_>>().join(", ");
        let end = if ran.code.is_empty() { "answered" } else { ran.code.as_str() };
        let (held, fits, told) = if check == "served" {
            let charge = at(sample, "charge").as_i64().ok_or("the samples give no charge for it")?.to_string();
            let other = if charged == charge { String::new() } else { format!(", stated {charge}") };
            let fits = matches!(&played, Ok((status, _)) if status == "completed");
            (ran.code.is_empty() && charged == charge, fits, format!("{end}, charged {charged}{other}"))
        } else {
            let price = if charged.is_empty() { "not charged".to_owned() } else { format!("charged {charged}") };
            let fits = matches!(&played, Ok((_, code)) if stated(code));
            (stated(&ran.code) && charged.is_empty(), fits, format!("{end}, {price}"))
        };
        let script = if closed { "only a program that ships gets it (OV-5)".to_owned() } else { script };
        Ok(Verdict::when(held && (fits || closed), format!("on the command layer: {told}; {script}")))
    }
}

/// The certified setups of the model, which the host gives to a run too.
pub fn setups(assets: &Path) -> Arc<c600_tools::kernel_rows::SetupTable> {
    Arc::new(c600_tools::kernel_rows::SetupTable::load(assets).expect("the certified setups"))
}
