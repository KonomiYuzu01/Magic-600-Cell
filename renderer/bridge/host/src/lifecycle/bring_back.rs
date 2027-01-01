//! The solve of a backup comes back as one of its own ([`crate::backup::m6h_backup_restore`]), as an opening that leaves the
//! open solve open.
//!
//! The worker writes it into a new folder beside its place, reads every piece of the backup on the way, and replays it there
//! as every solve is replayed: what does not open never gets its place. Until it is taken over the folder is one of a
//! creation that has begun, which nothing opens and which goes with the job. Every step in a folder is the worker's, the one
//! that gives the solve its place too: the solver may have chosen a drive that sleeps, or a share that is gone.

use std::fs;
use std::path::{Path, PathBuf};

use c600_command::{Error, Receipt, Status};
use c600_kernel::json::{self, Value};
use c600_session::persist::backup::Staged;
use c600_session::{sessions_root, Fresh};

use super::{fail, id, menu, prepare, resolved, storage, text, writable_solve, Asked, Ground, Replayed, RouteOutcome};
use crate::backup::{alike, Found, Unfit, Why, RESTORE_ROW};
use crate::turns::checked_menu;
use crate::{research, Failure, ShellHost};

/// What a way back was asked for.
pub(super) struct Asks {
    /// The solver's folder with the backup.
    from: PathBuf,
    /// The folder of the new solve, or `None` for a new one beside the other solves.
    place: Option<PathBuf>,
    menu: PathBuf,
    /// The folder of the open solve.
    open: Option<PathBuf>,
}

/// A solve that was brought back and stands beside its place. It is taken back when it is dropped.
pub(super) struct Back {
    staged: Staged,
    place: PathBuf,
    stood: Stood,
}

/// A solve that was brought back and has its place, as the window is told of it.
pub(super) struct Stood {
    unfinished: Vec<PathBuf>,
    made: Value,
}

/// The number of the opening that brings the backup in `from` back, to `place` or to a new folder beside the solves. `args`
/// may name the menu.
pub(crate) fn bring_back(
    shell: &mut ShellHost,
    from: PathBuf,
    place: Option<PathBuf>,
    args: &Value,
) -> Result<u64, Failure> {
    let menu = menu(shell, args)?;
    if shell.turns.is_some() && shell.lifecycle.active.is_none() {
        return Err(fail("a measured run brings no solve back"));
    }
    shell.no_opening()?;
    let open = shell.lifecycle.active.as_ref().map(|open| open.folder.clone());
    Ok(shell.open_beside(Asked::Restore(Asks { from, place, menu, open }), RESTORE_ROW, None))
}

impl Asks {
    /// The folder of the new solve. Nobody looked at it before.
    fn place(&self) -> Result<PathBuf, Failure> {
        let place = match &self.place {
            Some(place) => place.clone(),
            None => {
                let root = sessions_root().map_err(storage)?;
                fs::create_dir_all(&root).map_err(storage)?;
                root.join(id()?)
            }
        };
        let parent = place.parent().ok_or_else(|| fail("the new solve's folder has no parent folder"))?;
        crate::backup::reaches(parent).map_err(storage)?;
        let place =
            resolved(parent)?.join(place.file_name().ok_or_else(|| fail("the new solve's folder has no name"))?);
        writable_solve(&place)?;
        if self.open.as_ref().is_some_and(|open| place.starts_with(open)) {
            return Err(fail("choose a separate folder for the solve"));
        }
        Ok(place)
    }

    pub(super) fn replay(&self, ground: &mut Ground) -> Result<Replayed, Failure> {
        let unfit = |unfit: Unfit| unfit.failure();
        let place = self.place()?;
        let stop = ground.stopping();
        let found = Found::open(&self.from, &stop).map_err(unfit)?;
        let exact = ground.exact()?;
        let ours = checked_menu(exact.clone(), &self.menu, &ground.gate()?).map_err(fail)?;
        if found.menu().map_err(unfit)?.is_some_and(|theirs| !alike(&theirs, &exact.identity(Some(&ours)))) {
            return Err(Unfit::from(Why::Menu).failure());
        }
        // The backup is read once, piece by piece, and then the solve is replayed.
        let (members, steps) = found.sizes().map_err(unfit)?;
        // Nothing vouches for the number of steps until all is read.
        let (pieces, steps) = (members + 1, usize::try_from(steps).unwrap_or(usize::MAX));
        let whole = pieces.saturating_add(steps);
        ground.part(0, whole);
        let fresh = Fresh::start(&place, research::SOLVE).map_err(storage)?;
        let (folder, unfinished) = (fresh.path(), fresh.beside().to_vec());
        let read = |done| {
            ground.goes_on(done, pieces);
        };
        let staged = found.stage(&ground.kernel, fresh, &read, &stop)?;
        ground.part(pieces, whole);
        let ready = match prepare(ground, &folder, &self.menu, staged.view(), false) {
            Ok(ready) => ready,
            Err((code, why)) => {
                let why = format!("the backup reads whole, but its solve does not open: {why}");
                return Err((code, staged.fail(Error::new(c600_command::code::ENGINE_LOST, why)).detail));
            }
        };
        let at = ready.turns.position();
        if Ok(at.order) != found.sizes().map(|(_, steps)| steps).map_err(drop)
            || found.session().is_ok_and(|session| session != at.revision.session)
        {
            return Err(fail("the solve that came back is not the one that the backup names"));
        }
        let made = json::object([
            ("folder", text(&place.to_string_lossy())),
            ("session", text(&at.revision.session)),
            ("puzzle", text(ready.turns.puzzle().name())),
            ("step", Value::Int(at.order as i64)),
        ]);
        let back = Back { staged, place, stood: Stood { unfinished, made } };
        Ok(Replayed { ready, made: None, back: Some(back) })
    }
}

impl Replayed {
    /// Gives a solve that was brought back its place, which must still be free, if `decide` agrees right before.
    pub(super) fn stand(self, decide: &dyn Fn() -> bool) -> Result<Stood, Failure> {
        let Back { staged, place, stood } = self.back.ok_or_else(|| fail("no solve was brought back"))?;
        // Nobody else may have the folder open while it gets its place.
        drop(self.ready);
        // From here on the new solve is there, or the reason says that nobody knows.
        staged.publish(decide).map_err(|e| fail(told(&e.to_string(), &place)))?;
        Ok(stood)
    }
}

impl Stood {
    /// What the taking over of the opening `job` answers.
    pub(super) fn outcome(&self, job: u64) -> RouteOutcome {
        let (command, request) = (format!("opening/{job}"), String::new());
        let receipt = Receipt { command, request, job: Some(job), status: Status::Accepted };
        RouteOutcome { unfinished: self.unfinished.clone(), made: Some(self.made.clone()), ..RouteOutcome::of(receipt) }
    }
}

/// The store's reason, with the folder that the solve was to have.
fn told(why: &str, place: &Path) -> String {
    let place = place.to_string_lossy();
    if why.contains(&*place) {
        why.to_owned()
    } else {
        format!("{why} (the place of the solve is `{place}`)")
    }
}
