//! Approval of a verified closure for one entry, bound to the closure's bytes (RTE.45's `source_bound` variant; LG5.6).
//!
//! [`admit_program`] is the check an approval rests on. It refuses dynamic code first, then gives `c600-check`'s
//! findings for the entry's author column: [`c600_check::admit`] for an own, forked or imported tool, and for a
//! built-in tool the checker's refusal of another IR version first, then its diagnostics with the same capability
//! rows (BND.37, BND.56). [`approve`] binds the result to the closure digest, so [`crate::load`] refuses any other
//! bytes.
//!
//! [`approve_under`] and [`admit_program_under`] apply policy table version 1 (OV-5) through a [`HostPolicy`]: in the
//! solving profile an own or imported entry is admitted by `c600_check::admit_on` for the puzzle of the closure's identity
//! and a forked one by `c600_check::admit_fork_under`, with the closure's shipped modules and the fork's recorded lineage;
//! a built-in entry's separation reads the table's policy. The approval keeps the policy, so its record names the policy identity
//! and the run's boundary applies the same table ([`crate::Ready::run_with`]). [`approve`] is the interim reading, kept
//! for records that name it; [`crate::Modules`] approves under version 1.

use std::collections::BTreeSet;

use c600_check::{
    admit, admit_fork_under, admit_on, check, separation, AuthorClass, Grant, Policy, Separation, NEVER_GRANTED,
};
use c600_digest::sha256;
use c600_ir::{Program, EXEC_CONTRACT, IR_VERSION};
use c600_run::provenance::{self, digest_ref, Author, Json, Pin, Profile};

use crate::code::{IR_REJECTED, IR_VERSION_UNSUPPORTED, NOT_GRANTED};
use crate::{refuse, Closure, HostPolicy, Identity, Refusal, APPROVAL_FORMAT, FORM_VERSION};

/// What an approval is asked for: one entry, under one author class, profile, grant and policy (LG3.9, BND.17).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub module: String,
    pub function: String,
    pub author: Author,
    pub profile: Profile,
    pub grant: Grant,
    pub policy: Policy,
}

/// What admission found for an admitted entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub separation: Separation,
    /// The open cells of chapter 07's grant table the entry touches; they are not answers (BND.59).
    pub open_cells: Vec<&'static str>,
    /// A module that takes the exception of OV-9 away from the entry ([`c600_check::Admission::foreign`]).
    pub foreign: Option<String>,
}

/// Checks a program for one entry under the interim reading. Dynamic code is refused before any other finding; then
/// the first finding refuses.
pub fn admit_program(program: &Program, entry: &Entry) -> Result<Admitted, Refusal> {
    admit_with(program, entry, None)
}

/// [`admit_program`] under policy table version 1 (OV-5). `shipped` names the program's shipped modules, which the
/// host vouches for by source digest; [`approve_under`] computes it from the closure. `identity` is of the session that
/// the entry is to run in.
pub fn admit_program_under(
    program: &Program,
    entry: &Entry,
    policy: &HostPolicy,
    shipped: &BTreeSet<String>,
    identity: &Identity,
) -> Result<Admitted, Refusal> {
    admit_with(program, entry, Some((policy, shipped, identity)))
}

fn admit_with(
    program: &Program,
    entry: &Entry,
    v1: Option<(&HostPolicy, &BTreeSet<String>, &Identity)>,
) -> Result<Admitted, Refusal> {
    let report = check(program).map_err(|e| refuse(IR_REJECTED, e.0))?;
    let dynamic: BTreeSet<&str> =
        report.summaries.values().flat_map(|s| s.unresolved.iter().map(String::as_str)).collect();
    if !dynamic.is_empty() {
        let names: Vec<&str> = dynamic.into_iter().collect();
        let detail = format!(
            "dynamic code: the calls {} do not resolve to checked bytes, and the approved subset refuses them (RTE.45; \
             LX-3 code gap `dynamic_code`)",
            names.join(", ")
        );
        return Err(refuse(NOT_GRANTED, detail));
    }
    let (findings, separation, open_cells, foreign) = match entry.author {
        Author::Unknown => {
            return Err(refuse(NOT_GRANTED, "author `unknown` is never approved: no row admits it (BND.21)"));
        }
        Author::BuiltIn => {
            // Under version 1 a built-in entry is a shipped module's: the host vouches for it by source digest
            // ([`HostPolicy::shipped_in`]), so a solver's module never runs under the built-in column (BND.21, BND.84).
            if let Some((_, shipped, _)) = v1 {
                if !shipped.contains(&entry.module) {
                    let detail = format!(
                        "the entry `{}.{}` is approved as built-in, but `{}` is not a shipped module (OV-5, BND.21, \
                         BND.84)",
                        entry.module, entry.function, entry.module
                    );
                    return Err(refuse(NOT_GRANTED, detail));
                }
            }
            // A program for another IR version or execution contract has no summaries: it is refused with the
            // checker's code before the entry is looked up, as `c600_check::admit` and `admit_built_in` do (LG4.1).
            if let Some(d) = report.diagnostics.iter().find(|d| d.code == IR_VERSION_UNSUPPORTED) {
                return Err(finding(d.code, &d.module, &d.function, &d.path, &d.note));
            }
            let summary = report.summary(&entry.module, &entry.function).ok_or_else(|| no_entry(entry))?;
            let mut findings: Vec<Refusal> =
                report.diagnostics.iter().map(|d| finding(d.code, &d.module, &d.function, &d.path, &d.note)).collect();
            for cap in &summary.capabilities {
                let note = if NEVER_GRANTED.contains(cap) {
                    format!("{cap:?} access is never granted in 1.0 (LG3.8)")
                } else if !entry.grant.capabilities.contains(cap) {
                    format!("the run grants no {cap:?} capability; a declaration or an import supplies none (LG3.9)")
                } else {
                    continue;
                };
                // `c600-check`'s mapping: an ambient read or another capability (PHS.52, 16 November 2026).
                findings.push(finding(summary.ungranted(*cap), &entry.module, &entry.function, "entry", &note));
            }
            let policy = v1.map_or_else(|| entry.policy.clone(), |(p, _, _)| p.table().policy());
            (findings, separation(summary, &policy), Vec::new(), None)
        }
        Author::Own | Author::ForkedBuiltIn | Author::Imported if entry.profile == Profile::Solving && v1.is_some() => {
            let (policy, shipped, identity) = v1.expect("matched above");
            let (module, function) = (entry.module.as_str(), entry.function.as_str());
            let table = policy.table();
            let a = match entry.author {
                Author::ForkedBuiltIn => {
                    let lineage = policy.lineage(module);
                    admit_fork_under(
                        table,
                        program,
                        module,
                        function,
                        &lineage,
                        policy.research(),
                        &entry.grant,
                        shipped,
                    )
                }
                author => {
                    let class = if author == Author::Own { AuthorClass::Own } else { AuthorClass::Imported };
                    admit_on(identity.puzzle(), table, program, module, function, class, &entry.grant, shipped)
                }
            }
            .map_err(|e| refuse(IR_REJECTED, e.0))?;
            let findings = a.diagnostics.iter().map(|d| finding(d.code, &d.module, &d.function, &d.path, &d.note));
            (findings.collect(), a.separation, a.open_cells, a.foreign)
        }
        Author::Own | Author::ForkedBuiltIn | Author::Imported => {
            let profile = match entry.profile {
                Profile::Solving => c600_check::Profile::Solving,
                Profile::ToolAuthoring => c600_check::Profile::ToolAuthoring,
                Profile::Research => c600_check::Profile::Research,
            };
            let a = admit(program, &entry.module, &entry.function, profile, &entry.grant, &entry.policy)
                .map_err(|e| refuse(IR_REJECTED, e.0))?;
            let findings = a.diagnostics.iter().map(|d| finding(d.code, &d.module, &d.function, &d.path, &d.note));
            (findings.collect(), a.separation, a.open_cells, a.foreign)
        }
    };
    match findings.into_iter().next() {
        Some(first) => Err(first),
        None => Ok(Admitted { separation, open_cells, foreign }),
    }
}

fn finding(code: &'static str, module: &str, function: &str, path: &str, note: &str) -> Refusal {
    refuse(code, format!("{module}.{function} at {path}: {note}"))
}

fn no_entry(entry: &Entry) -> Refusal {
    refuse(IR_REJECTED, format!("the closure has no function `{}.{}`", entry.module, entry.function))
}

/// An approval: one entry of one closure, bound to the closure's digest (RTE.45, LG5.6). It is never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    pub identity: Identity,
    pub closure: [u8; 32],
    pub lock: [u8; 32],
    pub manifest: [u8; 32],
    /// Every module's source digest, sorted.
    pub modules: Vec<[u8; 32]>,
    /// The entry module's source digest: the producing module of the run's blocks (BND.22).
    pub module: [u8; 32],
    pub entry: Entry,
    pub contract: Pin,
    pub checker: Pin,
    pub admitted: Admitted,
    /// Policy table version 1 when the entry was approved under it; `None` for the interim reading.
    pub policy: Option<HostPolicy>,
}

impl Approval {
    /// The approval record's canonical bytes (FP.5; draft form `c600-approval-draft`).
    pub fn bytes(&self) -> Vec<u8> {
        let e = &self.entry;
        let grant = e.grant.capabilities.iter().map(|c| Json::Text(format!("{c:?}"))).collect();
        let enabled = match &self.policy {
            Some(policy) => policy.table().policy().enabled_declassifiers,
            None => e.policy.enabled_declassifiers.clone(),
        };
        let declassifiers = enabled.iter().map(|d| Json::text(d)).collect();
        // Under version 1 the record names the policy identity, so an approval under another policy is another record
        // (BND.27, BND.28); the interim record keeps its earlier form.
        let mut policy = vec![("declassifiers", Json::List(declassifiers))];
        if let Some(v1) = &self.policy {
            policy.push(("identity", Json::text(v1.identity())));
            // A fork is admitted by its recorded lineage, so the record names the lineage it was admitted under.
            if e.author == Author::ForkedBuiltIn {
                let lineage = v1.lineage(&e.module).into_iter().map(Json::text).collect();
                policy.push(("lineage", Json::List(lineage)));
            }
        }
        let s = self.admitted.separation;
        let payload = Json::object([
            ("author", Json::text(e.author.name())),
            ("checker", self.checker.json()),
            ("closure", digest_ref("content", &self.closure)),
            ("contract", self.contract.json()),
            ("entry", Json::object([("function", Json::text(&e.function)), ("module", Json::text(&e.module))])),
            ("grant", Json::List(grant)),
            ("ir", Json::object([("contract", Json::text(EXEC_CONTRACT)), ("version", Json::text(IR_VERSION))])),
            ("lock", digest_ref("content", &self.lock)),
            ("manifest", digest_ref("content", &self.manifest)),
            ("module", digest_ref("source", &self.module)),
            ("modules", Json::List(self.modules.iter().map(|d| digest_ref("source", d)).collect())),
            ("open_cells", Json::List(self.admitted.open_cells.iter().map(|c| Json::text(c)).collect())),
            ("policy", Json::Object(policy.into_iter().map(|(k, v)| (k.to_string(), v)).collect())),
            ("profile", Json::text(e.profile.name())),
            (
                "separation",
                Json::object([
                    ("prepares_previews", Json::Bool(s.prepares_previews)),
                    ("reads_state", Json::Bool(s.reads_state)),
                ]),
            ),
        ]);
        provenance::canonical(&Json::object([
            ("format", Json::text(APPROVAL_FORMAT)),
            ("identity", self.identity.json().clone()),
            ("payload", payload),
            ("provenance", Json::Null),
            ("version", Json::Int(FORM_VERSION)),
        ]))
    }

    pub fn digest(&self) -> [u8; 32] {
        sha256(&self.bytes())
    }
}

/// Approves one entry of a verified closure under a contract and checker pin, under the interim reading.
pub fn approve(closure: &Closure, entry: Entry, contract: Pin, checker: Pin) -> Result<Approval, Refusal> {
    approve_with(closure, entry, contract, checker, None)
}

/// Approves one entry of a verified closure under a contract and checker pin and policy table version 1 (OV-5).
pub fn approve_under(
    closure: &Closure,
    entry: Entry,
    contract: Pin,
    checker: Pin,
    policy: &HostPolicy,
) -> Result<Approval, Refusal> {
    approve_with(closure, entry, contract, checker, Some(policy))
}

fn approve_with(
    closure: &Closure,
    entry: Entry,
    contract: Pin,
    checker: Pin,
    policy: Option<&HostPolicy>,
) -> Result<Approval, Refusal> {
    let module = closure.module_digest(&entry.module).ok_or_else(|| no_entry(&entry))?;
    let admitted = match policy {
        Some(policy) => {
            let shipped = policy.shipped_in(closure)?;
            admit_program_under(&closure.program, &entry, policy, &shipped, &closure.identity)?
        }
        None => admit_program(&closure.program, &entry)?,
    };
    Ok(Approval {
        identity: closure.identity.clone(),
        closure: closure.digest,
        lock: closure.lock_digest,
        manifest: closure.manifest_digest,
        modules: closure.sources.keys().copied().collect(),
        module,
        entry,
        contract,
        checker,
        admitted,
        policy: policy.cloned(),
    })
}
