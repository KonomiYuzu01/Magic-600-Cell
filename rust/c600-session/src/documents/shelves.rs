//! The box of the solve as the window has it (ADR-D01.79; package P7-H1): the files that have a record, each with its place,
//! the document that has it open, and what a look at the disk found of it.
//!
//! The records are the command layer's ([`c600_command::CommandLayer::in_the_box`]), and nothing here changes one: a file
//! that is gone from the disk stays in the box until the solver takes it out. A look reads the disk on a thread of its own,
//! when the window asks for one ([`SharedDocuments::look_at`]). No answer waits for it, and none asks for it: a list says
//! what the last look found, and null for what no look has found. A folder that does not open says nothing of its files.
use super::*;

/// What a look found of a file.
struct Seen {
    /// Whether it was there; `None` when that could not be seen.
    there: Option<bool>,
    /// The pictures that a notebook names, by its cells; `None` for another file and for a notebook that does not read.
    pictures: Option<Value>,
}

/// The look that runs and what the last one found.
#[derive(Default)]
pub(super) struct Looks(Mutex<Looking>);

#[derive(Default)]
struct Looking {
    runs: bool,
    /// The files to look at next.
    wanted: Option<Vec<String>>,
    seen: BTreeMap<String, Seen>,
}

impl Looks {
    fn now(&self) -> MutexGuard<'_, Looking> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn running(&self) -> bool {
        self.now().runs
    }
}

/// What the thread of a look holds: weakly, since a session that is gone waits for no look, and a look goes on for nobody.
/// Dropped before the look has ended, it lets another one begin.
struct Runs(Option<Weak<Looks>>);

impl Runs {
    fn looks(&self) -> Option<Arc<Looks>> {
        self.0.as_ref()?.upgrade()
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        if let Some(looks) = self.looks() {
            looks.now().runs = false;
        }
    }
}

pub(super) fn look_at(files: Arc<dyn Files>, looks: &Arc<Looks>, wanted: Vec<String>) {
    {
        let mut now = looks.now();
        now.wanted = Some(wanted);
        if now.runs {
            return;
        }
        now.runs = true;
    }
    let runs = Runs(Some(Arc::downgrade(looks)));
    let _ = std::thread::Builder::new().name("box-look".to_owned()).spawn(move || run(files.as_ref(), runs));
}

fn run(files: &dyn Files, mut runs: Runs) {
    while let Some(looks) = runs.looks() {
        let wanted = {
            let mut now = looks.now();
            let Some(wanted) = now.wanted.take() else {
                // In one step with the look for a next list, so that no list is left without a look.
                (now.runs, runs.0) = (false, None);
                return;
            };
            wanted
        };
        drop(looks);
        let mut seen = BTreeMap::new();
        for file in wanted {
            if runs.looks().is_none() {
                return;
            }
            let found = look(files, &file);
            seen.insert(file, found);
        }
        if let Some(looks) = runs.looks() {
            looks.now().seen = seen;
        }
    }
}

fn look(files: &dyn Files, file: &str) -> Seen {
    let there = files.exists(file).ok();
    let reads = there == Some(true) && kind_of(file) == Some(DocumentKind::Notebook);
    let notebook = || notebook::read(&files.read_most(file, notebook::MAX_BYTES).ok()?).ok();
    let pictures = reads.then(notebook).flatten().map(|notebook| {
        let pictures = notebook.cells().iter().filter_map(|cell| match &cell.body {
            notebook::Body::Picture { name, bytes, .. } => Some(json::object([
                ("cell", text(&cell.id)),
                ("name", text(name)),
                ("bytes", Value::Int(i64::try_from(*bytes).unwrap_or(i64::MAX))),
            ])),
            _ => None,
        });
        Value::Array(pictures.collect())
    });
    Seen { there, pictures }
}

/// The open documents ([`Documents::opened`]). One that came back without its file has the name of that one, whose place in
/// the box is its own still.
pub(super) fn opened(store: &DocumentStore) -> Vec<Opened> {
    let own = store.saved_as.as_ref().map(|(place, _)| place.name.clone());
    let session = Opened { document: SESSION_DOCUMENT.to_owned(), kind: DocumentKind::Log, file: own };
    let others = store.documents.iter().map(|(id, doc)| Opened {
        document: id.clone(),
        kind: doc.kind,
        file: doc.named().map(str::to_owned),
    });
    std::iter::once(session).chain(others).collect()
}

impl DocumentStore {
    /// The box: `files` with their places, as [`c600_command::CommandLayer::in_the_box`] gives them, each as `{"file", "kind",
    /// "shelf", "pinned", "document", "there"}`. `document` is the open document that has the file, or null. `there` says
    /// whether the file was on the disk at the last look ([`SharedDocuments::look_at`]), and null where none has seen it.
    /// A notebook has `pictures` too, `[{"cell", "name", "bytes"}]` as its file named them at that look, or null.
    pub fn in_the_box<'a>(&self, files: impl IntoIterator<Item = (&'a str, Boxed)>) -> Value {
        let open = opened(self);
        let looks = self.looks.now();
        let entry = |(file, place): (&str, Boxed)| {
            // A document that has the file goes before one that had it.
            let has = |of: &&Opened| of.file.as_deref() == Some(file);
            let held = |of: &&Opened| self.documents.get(&of.document).is_none_or(|doc| doc.file.is_some());
            let of = open.iter().filter(has).find(held).or_else(|| open.iter().find(has));
            let kind = of.map(|of| of.kind).or_else(|| kind_of(file));
            let shelf = place.shelf.map(|shelf| shelf.name()).or_else(|| kind.map(DocumentKind::shelf));
            let seen = looks.seen.get(file);
            let or_null = |value: Option<Value>| value.unwrap_or(Value::Null);
            let entry = json::object([
                ("file", text(file)),
                ("kind", or_null(kind.map(|kind| text(kind.name())))),
                ("shelf", or_null(shelf.map(text))),
                ("pinned", Value::Bool(place.pinned == Some(true))),
                ("document", or_null(of.map(|of| text(&of.document)))),
                ("there", or_null(seen.and_then(|seen| seen.there).map(Value::Bool))),
            ]);
            match kind {
                Some(DocumentKind::Notebook) => {
                    filled(entry, [("pictures", or_null(seen.and_then(|seen| seen.pictures.clone())))])
                }
                _ => entry,
            }
        };
        Value::Array(files.into_iter().map(entry).collect())
    }
}
