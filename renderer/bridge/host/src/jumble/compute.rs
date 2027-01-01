//! Worker-side exact computations for the detailed Jumble observations; those of the gauges are in [`super::after`].
//! Delegates all math to `c600_jumble` (`state`, `observe::cuts`, `nu`, `corrections`, `levels`) on a read-only clone.

use c600_jumble::corrections;
use c600_jumble::levels::{self, Base, Derived, Labelled, Partial, Verdict};
use c600_jumble::model::NP;
use c600_jumble::nu::{self, I_A_MENU_IDENTITY, I_A_ORDER_DIGEST, MODULI, NAMES};
use c600_jumble::observe::cuts;
use c600_jumble::q5::{identity4, matmul, transpose};
use c600_jumble::state::{Cancel, Halt};
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use super::{after, Outcome, Payload, QueryKey, QueryKind};

const EXIT_CANCEL_STRIDE: usize = 4096;

fn text(s: &str) -> Value { Value::String(s.to_owned()) }
fn int(n: i64) -> Value { Value::Int(n) }

pub(super) fn run_query(exact: &Exact, derived: &Derived, q: &QueryKey, given: after::Given, cancel: Cancel) -> Result<Outcome, Halt> {
    cancel.check()?;
    match q.kind {
        QueryKind::Straddlers => compute_straddlers(exact, derived, q.cap.unwrap_or(0), q.budget, cancel),
        QueryKind::Covers => compute_covers(exact, derived, q.cap.unwrap_or(0), q.budget, cancel),
        QueryKind::Nu => compute_nu(exact, derived, &q.corrections, cancel),
        QueryKind::SeatChecks => compute_seat_checks(exact, derived, q.cap.unwrap_or(0), q.seat.unwrap_or(1), q.budget, cancel),
        QueryKind::ExitPieces => compute_exit_pieces(exact, derived, cancel),
        QueryKind::After => after::after(exact, derived.state(), q, given, cancel),
        QueryKind::Trend => after::trend(exact, derived.state(), given, cancel),
    }
}

fn compute_straddlers(exact: &Exact, derived: &Derived, cap: u32, budget: Option<u64>, cancel: Cancel) -> Result<Outcome, Halt> {
    let mut state = derived.state().clone();
    let set = state.straddler_set_until(exact, cap as usize, budget, cancel)?;
    if set.uncertain > 0 {
        return Ok(Outcome::CutOff(json::object([
            ("reason", text("eval_budget")),
            ("budget", budget.map_or(Value::Null, |b| int(b as i64))),
            ("uncertain", int(set.uncertain as i64)),
            ("exact_evaluations", int(set.exact_evaluations as i64)),
        ])));
    }
    let counts = json::object([
        ("signature", int(set.counts.signature as i64)),
        ("group_superset", int(set.counts.group_superset as i64)),
        ("piece_vertices", int(set.counts.piece_vertices as i64)),
    ]);
    let rows = set.certificates.iter().map(|c| (c.piece, c.to_json().canonical())).collect();
    Ok(Outcome::Complete(Payload::Straddlers {
        cap,
        blocked: !set.certificates.is_empty(),
        counts,
        exact_evaluations: set.exact_evaluations,
        rows,
    }))
}

fn compute_covers(exact: &Exact, derived: &Derived, cap: u32, budget: Option<u64>, cancel: Cancel) -> Result<Outcome, Halt> {
    let mut state = derived.state().clone();
    let val = cuts::covers_until(exact, &mut state, i64::from(cap), budget, cancel)?;
    match val.get("status").and_then(Value::as_str).unwrap_or("") {
        "completed" => {
            let domain = val.get("domain").cloned().unwrap_or(Value::Null);
            let parameters = val.get("parameters").cloned().unwrap_or(Value::Null);
            let rows = val
                .get("answers")
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .map(|r| (r.get("cap").and_then(Value::as_i64).unwrap_or(0) as u32, r.canonical()))
                .collect();
            Ok(Outcome::Complete(Payload::Covers { domain, parameters, rows }))
        }
        "cut_off" => Ok(Outcome::CutOff(json::object([
            ("reason", text("eval_budget")),
            ("budget", budget.map_or(Value::Null, |b| int(b as i64))),
            ("by", val.get("by").cloned().unwrap_or(Value::Null)),
            ("message", val.get("message").cloned().unwrap_or(Value::Null)),
        ]))),
        "error" | "invalid" => Ok(Outcome::Refused {
            code: "m6h:jumble.cap_not_misaligned".to_owned(),
            message: val.get("message").and_then(Value::as_str).unwrap_or("the cap is not admissible and misaligned").to_owned(),
        }),
        other => Err(Halt::Failed(format!("unexpected covers status `{other}`"))),
    }
}

fn nonzero_json(v: &nu::NuVector) -> Value {
    Value::Array(v.nonzero().into_iter().map(|(n, x)| Value::Array(vec![text(n), int(x)])).collect())
}

fn undefined_nu(reason: &str) -> Value {
    json::object([("defined", Value::Bool(false)), ("undefined", text(reason)), ("values", Value::Null), ("is_zero", Value::Null)])
}

fn compute_nu(exact: &Exact, derived: &Derived, set: &[(u32, i64)], cancel: Cancel) -> Result<Outcome, Halt> {
    cancel.check()?;
    let nu_part = match nu::nu(exact, Base::Derived(derived)).map_err(|e| Halt::Failed(e.0))? {
        Ok(part) => part,
        Err(r) => return Ok(Outcome::Refused { code: r.code.to_owned(), message: r.message }),
    };
    cancel.check()?;
    let cat = corrections::catalogue().map_err(|e| Halt::Failed(e.0))?;
    let nu_json = match &nu_part {
        Partial::Total(v) => json::object([
            ("defined", Value::Bool(true)),
            ("undefined", Value::Null),
            ("names", Value::Array(NAMES.iter().map(|n| text(n)).collect())),
            ("moduli", Value::Array(MODULI.iter().map(|&m| int(m)).collect())),
            ("values", v.to_json()),
            ("nonzero", nonzero_json(v)),
            ("fixed_nonzero", Value::Array(v.fixed_nonzero().into_iter().map(text).collect())),
            ("is_zero", Value::Bool(v.is_zero())),
            ("c5_convention", text(nu::C5_CONVENTION)),
            ("certificate_program_sha256", text(nu::CERTIFICATE_PROGRAM_SHA256)),
        ]),
        Partial::Undefined(reason) => undefined_nu(reason),
        Partial::Partial { .. } => undefined_nu(nu::PIECES_COLLIDE),
    };
    let check_json = if set.is_empty() {
        Value::Null
    } else {
        cancel.check()?;
        let pred_part = match corrections::correction_set_check(exact, Base::Derived(derived), set).map_err(|e| Halt::Failed(e.0))? {
            Ok(part) => part,
            Err(r) => return Ok(Outcome::Refused { code: r.code.to_owned(), message: r.message }),
        };
        let set_json = Value::Array(set.iter().map(|&(id, m)| Value::Array(vec![int(i64::from(id)), int(m)])).collect());
        match pred_part {
            Partial::Total(pred) => json::object([
                ("set", set_json),
                ("defined", Value::Bool(true)),
                ("undefined", Value::Null),
                ("predicted", pred.to_json()),
                ("nonzero", nonzero_json(&pred)),
                ("is_zero", Value::Bool(pred.is_zero())),
                ("labels_not_predicted", Value::Bool(true)),
            ]),
            Partial::Undefined(reason) => json::object([
                ("set", set_json), ("defined", Value::Bool(false)), ("undefined", text(&reason)),
                ("predicted", Value::Null), ("is_zero", Value::Null), ("labels_not_predicted", Value::Bool(true)),
            ]),
            Partial::Partial { .. } => json::object([
                ("set", set_json), ("defined", Value::Bool(false)), ("undefined", text(nu::PIECES_COLLIDE)),
                ("predicted", Value::Null), ("is_zero", Value::Null), ("labels_not_predicted", Value::Bool(true)),
            ]),
        }
    };
    let cat_rows = Value::Array(cat.rows().iter().map(|c| {
        json::object([("id", int(i64::from(c.id()))), ("family", text(c.family())), ("length", int(c.letters().len() as i64)), ("row", c.row().to_json())])
    }).collect());
    Ok(Outcome::Complete(Payload::Nu {
        value: json::object([("nu", nu_json), ("catalogue", cat_rows), ("check", check_json)]),
    }))
}

fn seat_items(exact: &Exact, menu: &Menu, seat: u8) -> Result<Vec<usize>, (String, String)> {
    if menu.identity != I_A_MENU_IDENTITY || menu.order != I_A_ORDER_DIGEST {
        return Err((c600_jumble::codes::MENU_BINDING_MISMATCH.to_owned(), "held seats require the pinned I_a menu in its recorded order".to_owned()));
    }
    let g = &menu.items[12].1;
    let mut gk = identity4();
    for _ in 0..seat {
        gk = matmul(g, &gk);
    }
    let gk_inv = transpose(&gk);
    let items: Vec<usize> = menu
        .items
        .iter()
        .enumerate()
        .filter(|(_, (_, m))| exact.kplus.index_of_matrix(&matmul(m, &gk_inv), &exact.model).is_some())
        .map(|(idx, _)| idx)
        .collect();
    if items.len() != 12 {
        return Err((c600_jumble::codes::MENU_BINDING_MISMATCH.to_owned(), format!("seat {seat} resolved to {} items, not 12", items.len())));
    }
    Ok(items)
}

/// Whether one of the four held seats has both of these items of `menu`.
pub(crate) fn one_seat(exact: &Exact, menu: &Menu, items: [u64; 2]) -> bool {
    let holds = |seat: Vec<usize>| items.iter().all(|&item| usize::try_from(item).is_ok_and(|item| seat.contains(&item)));
    (1..=4).any(|seat| seat_items(exact, menu, seat).is_ok_and(holds))
}

fn compute_seat_checks(exact: &Exact, derived: &Derived, cap: u32, seat: u8, budget: Option<u64>, cancel: Cancel) -> Result<Outcome, Halt> {
    let state = derived.state();
    let Some(menu) = state.menu() else {
        return Ok(Outcome::Refused {
            code: c600_jumble::codes::MENU_BINDING_MISMATCH.to_owned(),
            message: "held seats need a pinned I_a menu; free mode has no menu".to_owned(),
        });
    };
    let items = match seat_items(exact, menu, seat) {
        Ok(items) => items,
        Err((code, message)) => return Ok(Outcome::Refused { code, message }),
    };
    let cut_off = |done: usize| {
        Outcome::CutOff(json::object([
            ("reason", text("eval_budget")),
            ("budget", budget.map_or(Value::Null, |b| int(b as i64))),
            ("checked", int(done as i64)),
            ("total", int(12)),
        ]))
    };
    if budget.is_some() && state.clone().straddler_set_until(exact, cap as usize, budget, cancel)?.uncertain > 0 {
        return Ok(cut_off(0));
    }
    let mut checks = Vec::with_capacity(12);
    for (done, &item) in items.iter().enumerate() {
        cancel.check()?;
        let twist = menu.item_at(exact, cap as usize, item).map_err(|e| Halt::Failed(format!("cap {cap} item {item}: {e:?}")))?;
        let check = match cuts::release_check_until(exact, state, &([i64::from(cap), item as i64], twist.clone()), Some(i64::from(cap)), budget, cancel) {
            Ok(check) => check,
            Err(Halt::Cancelled) => return Err(Halt::Cancelled),
            Err(Halt::Failed(err)) => {
                if budget.is_some() {
                    let mut probe = state.clone();
                    if let Ok(out) = probe.apply(exact, &twist, budget, &[]) {
                        if out.status == c600_jumble::state::Status::Uncertain
                            || (out.status == c600_jumble::state::Status::Admissible
                                && probe.straddler_set_until(exact, cap as usize, budget, cancel)?.uncertain > 0)
                        {
                            return Ok(cut_off(done));
                        }
                    }
                }
                return Err(Halt::Failed(err));
            }
        };
        if check.get("failing_status").and_then(Value::as_str) == Some("uncertain") {
            return Ok(cut_off(done));
        }
        checks.push(json::object([("item", int(item as i64)), ("check", check)]));
    }
    Ok(Outcome::Complete(Payload::SeatChecks {
        value: json::object([
            ("cap", int(i64::from(cap))),
            ("seat", int(i64::from(seat))),
            ("items", Value::Array(items.iter().map(|&i| int(i as i64)).collect())),
            ("total", int(12)),
            ("checks", Value::Array(checks)),
        ]),
    }))
}

fn compute_exit_pieces(exact: &Exact, derived: &Derived, cancel: Cancel) -> Result<Outcome, Halt> {
    cancel.check()?;
    let state = derived.state();
    let labelled = Labelled::new(state);
    let mut verdict = levels::label_checkpoint_of(exact, &labelled, derived.reachability(), None).map_err(|e| Halt::Failed(e.0))?;
    if matches!(verdict, Verdict::Unknown(_)) {
        cancel.check()?;
        match nu::nu_of(exact, &labelled, derived.reachability()).map_err(|e| Halt::Failed(e.0))? {
            Ok(Partial::Total(row)) => {
                verdict = levels::label_checkpoint_of(exact, &labelled, derived.reachability(), Some(&row.values()[..])).map_err(|e| Halt::Failed(e.0))?;
            }
            Ok(_) => {}
            // `jumble.off` refuses with the same code (`c600_command::jumble::exit`).
            Err(r) => return Ok(Outcome::Refused { code: r.code.to_owned(), message: r.message }),
        }
    }
    match verdict {
        Verdict::Yes(evidence) => Ok(Outcome::Complete(Payload::ExitPieces {
            allowed: true, reason: None, detail: None, fact: None, checkpoint: Some(evidence), pieces: Vec::new(),
        })),
        Verdict::Unknown(reason) => Ok(Outcome::Complete(Payload::ExitPieces {
            allowed: false, reason: Some("not_shown_reachable".to_owned()), detail: Some(reason), fact: None, checkpoint: None, pieces: Vec::new(),
        })),
        Verdict::No(fact) => {
            let kind = fact.get("fact").and_then(Value::as_str).unwrap_or("unknown").to_owned();
            let pieces = match kind.as_str() {
                "off_lattice" => {
                    let mut out = Vec::with_capacity(state.off_lattice_count());
                    for p in 0..NP {
                        if p % EXIT_CANCEL_STRIDE == 0 { cancel.check()?; }
                        if state.pose_of(p).kidx().is_none() { out.push(p as u32); }
                    }
                    out
                }
                "centre_displaced" => levels::displaced_centres(exact, state).map_err(|e| Halt::Failed(e.0))?,
                "pieces_collide" => match levels::positions(exact, state).map_err(|e| Halt::Failed(e.0))? {
                    Partial::Partial { covered, .. } => {
                        let (mut out, mut cur) = (Vec::new(), 0usize);
                        for p in 0..NP as u32 {
                            if (p as usize) % EXIT_CANCEL_STRIDE == 0 { cancel.check()?; }
                            if covered.pieces.get(cur) == Some(&p) { cur += 1; } else { out.push(p); }
                        }
                        out
                    }
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            Ok(Outcome::Complete(Payload::ExitPieces {
                allowed: false, reason: Some(kind), detail: None, fact: Some(fact), checkpoint: None, pieces,
            }))
        }
    }
}
