//! ADR-D02 checkpoint C3.2 (finding F1, 27 November 2026): a piece style is bound to the revision the shell computed it
//! for. A style named for a revision handed out but not adopted yet is held by the host and set with that revision's
//! adoption, so the revision's first submitted frame draws it (focus-hidden pieces never show for a frame).

#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "references/mod.rs"]
mod references;

use std::path::{Path, PathBuf};
use std::ptr;

use c600_render::abi::{
    Sa2RoleEntry, Sa2RoleStyle, ROLE_SOLID, ROLE_TARGET, STYLE_CHANNEL_FILL, STYLE_CHANNEL_OUTLINE,
    STYLE_CHANNEL_SLICE, STYLE_CHANNEL_STATUS,
};
use c600_render::FakeCore;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const PIECES: usize = 177_120;

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn the_first_frame_of_a_new_revision_draws_the_style_set_for_it() {
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let fake = || unsafe { &mut (*shim).fake };
    let assets = checkout().join("assets").to_str().expect("UTF-8").to_owned();
    let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json").to_str().expect("UTF-8").to_owned();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("style-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let folder = folder.to_str().expect("UTF-8").to_owned();
    let mut host = ptr::null_mut();
    unsafe {
        assert_eq!(m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
        fake().complete();
        assert_eq!(m6h_pump(host), M6H_OK);
        assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
        let code = m6h_open_session(host, 1, folder.as_ptr(), folder.len(), menu.as_ptr(), menu.len(), ptr::null(), 0,
                                    ptr::null_mut());
        assert_eq!(code, M6H_OK);
        let mut frame = M6hFrame::default();
        assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
        let at = frame.engine_revision;
        // The focus layer's dim bit on piece 3 and a selection outline on piece 7, set for the adopted revision.
        let mut fill = vec![0u8; PIECES];
        fill[3] = 0x80;
        let mut outline = vec![0u8; PIECES];
        outline[7] = 2;
        let set = |revision: u64, channel: u32, bytes: &[u8], by_pose: u32| {
            m6h_set_piece_style(host, revision, channel, bytes.as_ptr(), bytes.len() as u32, by_pose)
        };
        assert_eq!(set(at, STYLE_CHANNEL_FILL, &fill, 0), M6H_OK);
        assert_eq!(set(at, STYLE_CHANNEL_OUTLINE, &outline, 0), M6H_OK);
        assert!(fake().piece_styles[0].as_deref() == Some(&fill[..]), "the adopted revision's style reaches the core");
        // Before the press the next revision is not handed out: refused, and nothing changes.
        assert_eq!(set(at + 1, STYLE_CHANNEL_FILL, &fill, 0), M6H_E_INVALID_ARGUMENT, "a revision not handed out");
        let mut out = M6hKey::default();
        assert_eq!(m6h_key_down(host, "KeyK".as_ptr(), 4, 0, &mut out), M6H_OK);
        assert_eq!((out.press, out.engine_revision), (M6H_PRESS_COMMITTED, at + 1));
        // The shell sends its style for the adopted revision and, after a committed press, for the revision handed out
        // (Shell.cs at each step): the second is held. A revision past it, a per-pose style for it and a bad byte are
        // refused.
        assert_eq!(set(at, STYLE_CHANNEL_FILL, &fill, 0), M6H_OK);
        assert_eq!(set(at + 1, STYLE_CHANNEL_FILL, &fill, 0), M6H_OK, "a pending revision's fill is held");
        assert_eq!(set(at + 1, STYLE_CHANNEL_OUTLINE, &outline, 0), M6H_OK, "a pending revision's outline is held");
        // ADR-D01.65's status channel (the last one) is held the same way.
        let mut status = vec![0u8; PIECES];
        status[5] = 1;
        assert_eq!(set(at + 1, STYLE_CHANNEL_STATUS, &status, 0), M6H_OK, "a pending revision's status is held");
        assert_eq!(set(at + 2, STYLE_CHANNEL_FILL, &fill, 0), M6H_E_INVALID_ARGUMENT, "a revision not handed out");
        assert_eq!(set(at + 1, STYLE_CHANNEL_FILL, &fill[..4], 1), M6H_E_UNAVAILABLE, "a per-pose style for a pending one");
        assert_eq!(set(at + 1, STYLE_CHANNEL_OUTLINE, &fill, 0), M6H_E_INVALID_ARGUMENT, "the dim bit in an outline");
        let mut frames = 0;
        while frame.engine_revision < at + 1 {
            assert!(frames < 400, "the twist's revision was never adopted");
            assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
            frames += 1;
        }
        // The first frame submitted at the new revision: nothing adopts after its submission, so the style the core
        // holds now is the style it drew with.
        assert_eq!(frame.engine_revision, at + 1);
        assert!(fake().piece_styles[0].as_deref() == Some(&fill[..]), "the fill set for the new revision is drawn");
        assert!(fake().piece_styles[1].as_deref() == Some(&outline[..]), "the outline set for the new revision is drawn");
        assert!(
            fake().piece_styles[STYLE_CHANNEL_STATUS as usize].as_deref() == Some(&status[..]),
            "the status set for the new revision is drawn"
        );
        // The old revision's style no longer attaches to the new one: refused as stale, and the drawn style stays.
        assert_eq!(set(at, STYLE_CHANNEL_OUTLINE, &vec![0u8; PIECES], 0), M6H_E_UNAVAILABLE, "a stale revision");
        assert!(fake().piece_styles[1].as_deref() == Some(&outline[..]), "a stale style changes nothing");
        m6h_destroy(host);
        drop(Box::from_raw(shim));
    }
}

/// LF1 (27 November 2026): the slice channel and the status channel follow the outline and fill. The shell sends both
/// for the revision a committed press handed out (the status bytes with the position marks read on that head), and
/// every frame of the twist draws the channels set for its own revision: never the old revision's on the new poses.
#[test]
fn a_twist_under_the_slice_or_a_status_pattern_draws_no_frame_with_another_revisions_channel() {
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let fake = || unsafe { &mut (*shim).fake };
    let assets = checkout().join("assets").to_str().expect("UTF-8").to_owned();
    let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json").to_str().expect("UTF-8").to_owned();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("channels-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let folder = folder.to_str().expect("UTF-8").to_owned();
    let mut host = ptr::null_mut();
    unsafe {
        assert_eq!(m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
        fake().complete();
        assert_eq!(m6h_pump(host), M6H_OK);
        assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
        let code = m6h_open_session(host, 1, folder.as_ptr(), folder.len(), menu.as_ptr(), menu.len(), ptr::null(), 0,
                                    ptr::null_mut());
        assert_eq!(code, M6H_OK);
        let mut frame = M6hFrame::default();
        assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
        let at = frame.engine_revision;
        let set = |revision: u64, channel: u32, bytes: &[u8]| {
            m6h_set_piece_style(host, revision, channel, bytes.as_ptr(), bytes.len() as u32, 0)
        };
        let one = |piece: usize, value: u8| {
            let mut bytes = vec![0u8; PIECES];
            bytes[piece] = value;
            bytes
        };
        // The old revision's inside layer and statuses, and the new revision's (different pieces).
        let (inside_old, inside_new) = (one(11, 1), one(12, 1));
        let (status_old, status_new) = (one(5, 1), one(6, 2));
        assert_eq!(set(at, STYLE_CHANNEL_SLICE, &inside_old), M6H_OK);
        assert_eq!(set(at, STYLE_CHANNEL_STATUS, &status_old), M6H_OK);
        let mut mask = vec![0u8; PIECES];
        let slot = [0u32];
        assert_eq!(m6h_status_targets(host, at, 2, slot.as_ptr(), 1, mask.as_mut_ptr()), M6H_OK, "the adopted head");
        let mut out = M6hKey::default();
        assert_eq!(m6h_key_down(host, "KeyK".as_ptr(), 4, 0, &mut out), M6H_OK);
        assert_eq!((out.press, out.engine_revision), (M6H_PRESS_COMMITTED, at + 1));
        // The head handed out is read before its adoption (the status bytes' position marks); the adopted revision is
        // no longer the head, and a revision past the head is refused.
        assert_eq!(m6h_status_targets(host, at + 1, 2, slot.as_ptr(), 1, mask.as_mut_ptr()), M6H_OK, "the pending head");
        assert_eq!(m6h_status_targets(host, at, 2, slot.as_ptr(), 1, mask.as_mut_ptr()), M6H_E_UNAVAILABLE, "not the head");
        assert_eq!(m6h_status_targets(host, at + 2, 2, slot.as_ptr(), 1, mask.as_mut_ptr()), M6H_E_UNAVAILABLE);
        // The shell's step after the press: both channels for the adopted revision again and for the one handed out.
        assert_eq!(set(at, STYLE_CHANNEL_SLICE, &inside_old), M6H_OK);
        assert_eq!(set(at, STYLE_CHANNEL_STATUS, &status_old), M6H_OK);
        assert_eq!(set(at + 1, STYLE_CHANNEL_SLICE, &inside_new), M6H_OK, "a pending revision's slice is held");
        assert_eq!(set(at + 1, STYLE_CHANNEL_STATUS, &status_new), M6H_OK, "a pending revision's status is held");
        // A frame call may adopt after its submission (it waits briefly for a pending build), so the core's channels
        // are checked against the revision the core has adopted at every point the test can observe: a frame is
        // submitted with the adopted revision's channels, so no frame draws another revision's.
        let check = |when: &str| {
            let adopted = fake().adoptions.last().map(|a| a.0);
            let (inside, status) = match adopted {
                Some(r) if r == at => (&inside_old, &status_old),
                Some(r) if r == at + 1 => (&inside_new, &status_new),
                r => panic!("{when}: the core adopted {r:?}"),
            };
            let drawn = &fake().piece_styles;
            assert!(
                drawn[STYLE_CHANNEL_SLICE as usize].as_deref() == Some(&inside[..]),
                "{when}: the core holds another revision's slice at revision {adopted:?}"
            );
            assert!(
                drawn[STYLE_CHANNEL_STATUS as usize].as_deref() == Some(&status[..]),
                "{when}: the core holds another revision's status at revision {adopted:?}"
            );
            adopted
        };
        check("before the twist's frames");
        let (mut frames, mut new_frames) = (0, 0);
        while new_frames < 3 {
            assert!(frames < 400, "the twist's revision was never adopted");
            assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
            frames += 1;
            assert!(frame.engine_revision == at || frame.engine_revision == at + 1, "a frame at {}", frame.engine_revision);
            if check("after a frame") == Some(at + 1) && frame.engine_revision == at + 1 {
                new_frames += 1;
            }
        }
        m6h_destroy(host);
        drop(Box::from_raw(shim));
    }
}

#[test]
fn never2_state_of_one_revision_and_reference_pane() {
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let fake = || unsafe { &mut (*shim).fake };
    let assets = checkout().join("assets").to_str().expect("UTF-8").to_owned();
    let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json").to_str().expect("UTF-8").to_owned();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("role-rev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let folder = folder.to_str().expect("UTF-8").to_owned();
    let mut host = ptr::null_mut();
    unsafe {
        assert_eq!(m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
        assert_eq!(m6h_bind_role_style(host, Some(common::role_style_set)), M6H_OK);
        let mut roles = Sa2RoleStyle::default();
        roles.entries[ROLE_TARGET as usize] = Sa2RoleEntry { shape: ROLE_SOLID, width: 0.08, pad: [0.0; 2], colour: [1.0, 0.5, 0.0, 1.0] };
        assert_eq!(m6h_set_role_style(host, &roles), M6H_OK);
        assert_eq!(fake().role_style, Some(roles));
        let mut bad_roles = roles;
        bad_roles.entries[1].shape = 9;
        assert_eq!(m6h_set_role_style(host, &bad_roles), M6H_E_INVALID_ARGUMENT);
        assert_eq!(fake().role_style, Some(roles), "refused role table leaves previous table");
        fake().complete();
        assert_eq!(m6h_pump(host), M6H_OK);
        assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
        assert_eq!(
            m6h_open_session(host, 1, folder.as_ptr(), folder.len(), menu.as_ptr(), menu.len(), ptr::null(), 0, ptr::null_mut()),
            M6H_OK
        );
        let mut frame = M6hFrame::default();
        assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
        let at = frame.engine_revision;
        let mut old_status = vec![0u8; PIECES];
        old_status[5] = 6 | (1 << 6); // just moved + Target
        assert_eq!(
            m6h_set_piece_style(host, at, STYLE_CHANNEL_STATUS, old_status.as_ptr(), old_status.len() as u32, 0),
            M6H_OK,
            "pattern 6 + role byte accepted on current revision"
        );
        let mut out = M6hKey::default();
        assert_eq!(m6h_key_down(host, "KeyK".as_ptr(), 4, 0, &mut out), M6H_OK);
        assert_eq!((out.press, out.engine_revision), (M6H_PRESS_COMMITTED, at + 1));
        let mut new_status = vec![0u8; PIECES];
        new_status[8] = 2 << 6; // Wanted on a different piece
        assert_eq!(
            m6h_set_piece_style(host, at + 1, STYLE_CHANNEL_STATUS, new_status.as_ptr(), new_status.len() as u32, 0),
            M6H_OK,
            "new revision status held"
        );
        let mut frames = 0;
        while frame.engine_revision < at + 1 {
            assert!(frames < 400, "new revision adopted");
            assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
            frames += 1;
        }
        assert_eq!(
            fake().piece_styles[STYLE_CHANNEL_STATUS as usize].as_deref(),
            Some(&new_status[..]),
            "old revision's role/just-moved must never draw on the new revision"
        );
        assert_eq!(
            m6h_set_piece_style(host, at, STYLE_CHANNEL_STATUS, old_status.as_ptr(), old_status.len() as u32, 0),
            M6H_E_UNAVAILABLE,
            "stale revision status refused"
        );
        // Earlier-state reference pane refuses live style and draws with no live role/just-moved from the live head.
        let ref_slot = references::install(&mut *host);
        assert_eq!(m6h_set_pane(host, 0, VIEW.0, 0, 0, SIZE.0 / 2, SIZE.1, 1), M6H_OK);
        assert_eq!(m6h_set_pane(host, 1, VIEW.0, (SIZE.0 / 2) as i32, 0, SIZE.0 / 2, SIZE.1, 1), M6H_OK);
        assert!((*host).set_pane_reference(1, ref_slot).is_err(), "reference pane must refuse a live style slot");
        assert_eq!(m6h_set_pane(host, 1, VIEW.0, (SIZE.0 / 2) as i32, 0, SIZE.0 / 2, SIZE.1, 0), M6H_OK);
        (*host).set_pane_reference(1, ref_slot).unwrap();
        fake().complete();
        assert_eq!(m6h_frame(host, &mut frame), M6H_OK);
        assert_eq!((frame.panes, frame.held), (2, 0), "composite frame drew live pane + reference pane");
        fake().complete();
        let panes = fake().submitted_panes.last().expect("submitted panes");
        assert_eq!((panes[0].style, panes[1].style, panes[1].resource_set), (1, 0, 0), "reference pane carries no live style");
        let ref_src = (*host).pane_source(1).expect("reference pane source");
        assert_eq!((ref_src.slot, ref_src.revision), (ref_slot, 1), "reference pane drew the earlier state");
        assert_eq!((*host).pane_source(0).expect("live pane source").slot, 0, "live pane drew live head");
        assert_eq!(m6h_set_role_style(host, ptr::null()), M6H_OK);
        assert_eq!(fake().role_style, None);
        m6h_destroy(host);
        drop(Box::from_raw(shim));
    }
}
