//! EJ's private checker. Never forward engine, filesystem or script diagnostics to the caller.
use super::{copied_session, ej, load_exact, Kernel, LeftHeights};
use c600_check::{Grant, Policy};
use c600_command::{CommandLayer, Table};
use c600_digest::{sha256, sha256_hex};
use c600_ir::{Effect, FnKind, Ty};
use c600_jumble_tool::{rows::Rows, word::Alphabet};
use c600_kernel::json::Value;
use c600_module::{resolve, verify, Binding, Entry, Files, Identity, Manifest, Modules};
use c600_run::{
    boundary::Store,
    provenance::{Author, Json, Profile},
    value::Value as V,
};
use c600_session::{command_store::JournalStore, disk::FsDisk};
use c600_tools::{
    modules::ModuleRun,
    process::ProcessHost,
    tool::{checker, contract, limits},
};
use std::{fs, io::Write, path::Path, time::Instant};

fn bind(source: &[u8], session: &Identity) -> Option<Binding> {
    let manifest = Manifest {
        module: "checker".into(),
        edition: "6cs-1".into(),
        source: sha256(source),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![session.clone()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", source);
    let lock = resolve(&manifest, &files).ok()?.bytes();
    let checked = verify(&manifest, &lock, &files, session).ok()?;
    let functions = &checked.program.modules.iter().find(|m| m.name == "checker")?.functions;
    let f = functions.iter().find(|f| f.name == "check" && f.exported && f.kind == FnKind::Command)?;
    let Ty::Record(fields) = &f.result.ty else { return None };
    if f.params.len() != 1
        || f.params[0].ty.ty != Ty::Nat
        || f.params[0].ty.display
        || f.result.display
        || fields.len() != 4
        || fields
            .iter()
            .any(|(k, v)| v.display || !matches!((k.as_str(), &v.ty), ("covered" | "holds" | "done", Ty::Bool) | ("cases", Ty::Nat)))
        || f.effects.as_ref()?.effects.iter().any(|e| *e != Effect::ReadSnapshot)
    {
        return None;
    }
    // Same complete export set, solving profile and v1 host policy as programs.rs.
    let entries: Vec<_> = functions
        .iter()
        .filter(|f| f.exported && matches!(f.kind, FnKind::Command | FnKind::View))
        .map(|f| Entry {
            module: "checker".into(),
            function: f.name.clone(),
            author: Author::Own,
            profile: Profile::Solving,
            grant: Grant::none(),
            policy: Policy::interim(),
        })
        .collect();
    let modules = Modules::new(session.clone(), contract(), checker(), Grant::none());
    let candidate = modules.check(&manifest, &lock, &files, &entries).ok()?;
    modules.activate_module("checker", None, candidate.digest, candidate.reference).ok()?;
    let binding = modules.bind("checker", "check").ok()?;
    (!binding.approval().admitted.separation.prepares_previews).then_some(binding)
}

fn check(
    layer: &CommandLayer<JournalStore>,
    exact: &c600_jumble::Context,
    source: &[u8],
    closed: &str,
) -> Result<Value, &'static str> {
    let state = layer.jumbled().ok_or("Jumble must be on")?.state();
    let Value::Object(mut result) =
        LeftHeights::new().and_then(|mut h| h.summary(exact, state)).map_err(|_| "cannot measure the state")?
    else {
        return Err("missing heights");
    };
    let height = result
        .get("heights")
        .and_then(Value::as_object)
        .and_then(|m| m.keys().filter_map(|k| k.parse::<i64>().ok()).max())
        .ok_or("missing height")?;
    let alphabet = Alphabet::of(exact, state.menu().ok_or("missing menu")?).map_err(|_| "wrong menu")?;
    let id = alphabet.identity();
    let field = |s: &Option<String>| s.as_deref().map_or(Json::Null, Json::text);
    let session = Identity::from_json(&Json::object([
        ("contract_rev", field(&id.contract_rev)),
        ("menu_id", field(&id.menu_id)),
        ("menu_order", field(&id.menu_order)),
        ("model_id", Json::text(&id.model_id)),
        ("puzzle", Json::text("jumbling")),
    ]))
    .map_err(|_| "wrong identity")?;
    let binding = bind(source, &session).ok_or("checker refused or wrong entry")?;
    let mut run = ModuleRun {
        session,
        menu: Some(alphabet.pinned().map_err(|_| "cannot pin menu")?),
        base: c600_tools::bridge::base(layer.revision()),
        run: String::new(),
        inputs: vec![],
        args: vec![],
        limits: limits(layer.budget_ceiling()),
    };
    let path = std::env::current_exe()
        .map_err(|_| "no runtime")?
        .with_file_name(format!("c600-shell-runtime{}", std::env::consts::EXE_SUFFIX));
    let mut process = ProcessHost::new(path);
    process.deadline = Some(c600_shell_host::programs::RUN_DEADLINE);
    let start = Instant::now();
    let (mut covered, mut holds, mut cases) = (true, true, 0i64);
    for page in 0..600 {
        run.run = format!("ej-{page}");
        run.args = vec![V::int(page)];
        let mut store = Store::default();
        let mut rows = Rows::at_head(exact, layer);
        let bound = process.run_bound(&binding, &run, &mut rows, &mut store).map_err(|_| "checker run refused")?;
        if !bound.outcome.shell.is_empty() || !store.records.is_empty() || bound.outcome.run.output.is_none() {
            return Err("checker run failed");
        }
        let Some(V::Record(r)) = bound.outcome.run.value else { return Err("missing answer") };
        let flag = |key| match r.get(key) {
            Some(V::Bool(b)) => Ok(*b),
            _ => Err("missing flag"),
        };
        let Some(V::Int(n)) = r.get("cases") else { return Err("missing count") };
        cases = cases.checked_add(i64::try_from(n.as_ref()).map_err(|_| "count overflow")?).ok_or("count overflow")?;
        covered &= flag("covered")?;
        holds &= flag("holds")?;
        if flag("done")? {
            if !binding.approval().admitted.separation.reads_state {
                return Err("no state read in checker");
            }
            if covered && cases == 0 {
                return Err("no cases checked");
            }
            for (key, value) in [
                ("format", Value::String("c600-ej-check-1".into())),
                ("class", Value::String("jumbling".into())),
                ("checker", Value::String(sha256_hex(source))),
                ("closed", Value::String(closed.into())),
                ("height", Value::Int(height)),
                ("covered", Value::Bool(covered)),
                ("holds", Value::Bool(holds)),
                ("cases", Value::Int(cases)),
                ("done", Value::Bool(true)),
                ("elapsed_ms", Value::Int(start.elapsed().as_millis() as i64)),
            ] {
                result.insert(key.into(), value);
            }
            return Ok(Value::Object(result));
        }
    }
    Err("checker did not finish in 600 pages")
}

pub fn run(assets: &Path, menu: &Path, session: &Path, checker: &Path, seal: &str, closed: &str, out: &Path) -> Result<(), String> {
    if closed.len() != 64 || !closed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("missing unit seal".into());
    }
    let source = fs::read(checker).map_err(|_| "missing checker.6cs")?;
    if sha256_hex(&source) != seal {
        return Err("checker seal differs".into());
    }
    let parent = out.parent().and_then(|p| p.canonicalize().ok()).ok_or("no output directory")?;
    if parent.starts_with(session.canonicalize().map_err(|_| "missing solve")?) {
        return Err("output inside solve".into());
    }
    let (copy, digest) = copied_session(assets, menu, session).map_err(|_| "cannot reopen solve")?;
    // Reopen the same copy with the public layer API. Rows::at_head retains the witnessed base and protection.
    let kernel = Kernel::load(assets).map_err(|_| "missing model")?;
    let exact = load_exact(assets).map_err(|_| "missing exact model")?;
    let (menu, _) = ej::load_menu_file(&exact, menu).map_err(|_| "invalid menu")?;
    let store = JournalStore::open(Box::new(FsDisk::existing(copy.path()))).map_err(|_| "invalid journal")?;
    let secret = c600_shell_host::lifecycle::secret(copy.path()).map_err(|_| "cannot start session")?;
    let menu = std::sync::Arc::into_inner(menu).ok_or("cannot take menu")?;
    let layer = CommandLayer::open_with_menu(kernel.into(), Table::h08(), secret, store, exact.clone(), menu)
        .map_err(|_| "cannot replay journal")?;
    if layer.revision().digest != digest {
        return Err("reopened state disagrees with resume".into());
    }
    let answer = check(&layer, &exact, &source, closed)?;
    let mut file = fs::File::create_new(out).map_err(|_| "cannot create result")?;
    writeln!(file, "{}", answer.canonical()).map_err(|_| "cannot write result".into())
}
