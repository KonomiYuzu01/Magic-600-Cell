//! What an import does with the parts of a solve that a log carries beside its moves (P3-H).

mod common;

use c600_command::{CheckedFile, Documents, Table};
use c600_kernel::json::Value;
use c600_log::solve::{Holds, Layer, Parts};
use c600_log::{write, Recorder};
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, MemFiles};
use c600_session::JournalStore;

/// Until an import takes the layers of locks over, it refuses a log with a closed one, with the word of a build that does not
/// know such layers: otherwise the solve would open unlocked. An open layer holds nothing, so it stops no import.
#[test]
fn no_import_opens_a_closed_layer_unseen() {
    let k = common::kernel();
    let files = MemFiles::new();
    let store = JournalStore::create(Box::new(MemDisk::new())).unwrap();
    let own = "sessions/s1.c600log";
    let mut docs = DocumentStore::new(k.clone(), Table::h08(), store.history_reader(), Box::new(files.clone()), own);
    for (on, file) in [(true, "logs/closed.c600log"), (false, "logs/open.c600log")] {
        let mut log = Recorder::new(&k).finish();
        let layer = Layer { name: "Cross".to_owned(), on, holds: Holds { orbits: [3].into(), ..Holds::default() } };
        log.solve = Parts { layers: [(1, layer)].into(), ..Parts::default() };
        let bytes = write(&log).unwrap();
        files.put(file, &bytes);
        let answer = docs.check(file).unwrap();
        assert_eq!(answer.get("passed"), Some(&Value::Bool(!on)), "{file}");
        let checked = CheckedFile { file: file.to_owned(), sha256: c600_digest::sha256_hex(&bytes) };
        let plan = docs.import_plan(&checked);
        assert_eq!(plan.err().map(|e| e.code), on.then_some("PS2:input.persistence_version"), "{file}");
    }
}
