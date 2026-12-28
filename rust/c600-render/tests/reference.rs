//! ABI 12 state and lifetime checks against the fake. Pixel evidence comes from the native WARP test.
mod support;

use c600_display::host::Backend;
use c600_display::plan::ViewId;
use c600_display::produce;
use c600_render::abi::*;
use c600_render::{CoreAbi, EngineImage, FakeCore, PaneSpec, PoseArrays, PreparationInput, RenderBackend};
use support::{bundle, frame_input, geometry, limits, twisted, CAMERA, SIZE, V1};

fn image(labels: &[u32], revision: u64) -> EngineImage<'_> {
    EngineImage { revision, labels, digest: [revision as u8; 32], pose: None }
}

fn frame() -> (Sa2FrameInput, [Sa2Pane; 2]) {
    let input = Sa2FrameInput {
        device_epoch: 1,
        surface: 1,
        sequence: 1,
        view: 1,
        view_generation: 1,
        engine_revision: 2,
        viewport_width: SIZE.0,
        viewport_height: SIZE.1,
        camera_matrix: CAMERA,
        ..Sa2FrameInput::new()
    };
    let pane = Sa2Pane {
        view: 1,
        view_generation: 1,
        width: SIZE.0 / 2,
        height: SIZE.1,
        camera_matrix: CAMERA,
        ..Sa2Pane::default()
    };
    (input, [pane, Sa2Pane { view: 2, x: pane.width as i32, ..pane }])
}

#[test]
fn the_bridge_keeps_live_and_reference_picks_separate() {
    let mut backend = RenderBackend::new(FakeCore::new(SIZE), limits());
    let state = twisted();
    let at = |revision| bundle(state, &produce::revision(&geometry().identity, revision, state));
    backend.adopt_engine(&at(1)).unwrap();
    let slot = backend.upload_reference(&at(0)).unwrap();
    assert_eq!(backend.core.adoptions.len(), 1);
    let pane = PaneSpec {
        view: V1,
        view_generation: 1,
        publication_generation: 0,
        camera: 0,
        x: 0,
        y: 0,
        width: SIZE.0 / 2,
        height: SIZE.1,
        flags: 0,
        style: 0,
    };
    let panes = vec![pane, PaneSpec { view: ViewId(2), x: pane.width as i32, ..pane }];
    for p in &panes {
        backend.set_camera_matrix(p.view, 0, CAMERA);
    }
    backend.set_reference_panes(panes.clone(), vec![0, slot]).unwrap();
    assert!(backend.set_reference_panes(panes.clone(), vec![0]).is_err());
    let id = backend.submit_frame(frame_input(1, 0, 0)).unwrap();
    assert!(backend.frame_reference(id, 1).is_err());
    backend.core.place(500, 30, SLOTS - 1);
    let pick = backend.request_pick(id, 500, 30).unwrap();
    assert!(backend.poll_pick_row(pick).is_err());
    assert_eq!(backend.poll_pick_reference(pick).unwrap().0.state, PICK_PENDING);
    backend.adopt_engine(&at(2)).unwrap();
    backend.retire_reference(slot).unwrap();
    backend.core.complete();
    let (row, source) = backend.poll_pick_reference(pick).unwrap();
    assert_eq!((row.state, row.instance, source.slot, source.revision), (PICK_READY, SLOTS as u32, slot, 0));
    assert_eq!(backend.frame_reference(id, 1).unwrap(), source);
    let live = backend.frame_reference(id, 0).unwrap();
    assert_eq!((live.slot, live.revision, live.digest), (0, 1, source.digest));
    let stale = backend.request_pick(id, 500, 30).unwrap();
    assert_eq!(backend.poll_pick_reference(stale).unwrap().0.stale, PICK_STALE_ENGINE);
    backend.set_panes(panes);
    let mut input = frame_input(2, 0, 0);
    input.stamp.engine_revision = 2;
    let next = backend.submit_frame(input).unwrap();
    backend.core.complete();
    assert_eq!(backend.frame_reference(next, 1).unwrap().slot, 0);
}

#[test]
fn invalid_uploads_and_bindings_are_transactional() {
    let mut core = FakeCore::new(SIZE);
    let mut labels: Vec<_> = (0..SLOTS as u32).collect();
    core.engine_adopt(&image(&labels, 2)).unwrap();
    let slot = core.reference_create(0).unwrap();
    let (input, mut panes) = frame();
    let slots = [slot, 0];
    assert_eq!(core.frame_submit_references(&input, &panes, &slots), Err(Status::WRONG_STATE));
    labels[SLOTS - 1] = SLOTS as u32;
    assert_eq!(core.reference_prepare(slot, &image(&labels, 1)), Err(Status::INVALID_ARGUMENT));
    labels[SLOTS - 1] -= 1;
    core.reference_prepare(slot, &image(&labels, 1)).unwrap();
    assert_eq!(core.reference_prepare(slot, &image(&labels, 3)), Err(Status::WRONG_STATE));
    assert_eq!(core.frame_submit_references(&input, &panes, &[slot]), Err(Status::INVALID_ARGUMENT));
    let stale = Sa2FrameInput { engine_revision: 1, ..input };
    assert_eq!(core.frame_submit_references(&stale, &panes, &slots), Err(Status::WRONG_STATE));
    panes[0].style = 1;
    assert_eq!(core.frame_submit_references(&input, &panes, &slots), Err(Status::INVALID_ARGUMENT));
    panes[0].style = 0;
    panes[0].flags = PANE_PREVIEW;
    assert_eq!(core.frame_submit_references(&input, &panes, &slots), Err(Status::INVALID_ARGUMENT));
    panes[0].flags = 0;
    assert_eq!(core.frame_submit_references(&input, &panes, &slots), Ok(1));
}

#[test]
fn in_flight_capture_holds_budget_and_stale_tickets_cannot_read() {
    let mut core = FakeCore::new(SIZE);
    let labels: Vec<_> = (0..SLOTS as u32).collect();
    assert_eq!(core.reference_create(MAX_POSES as u32), Err(Status::REFERENCE_BUDGET));
    let slots: Vec<_> = (0..12).map(|_| core.reference_create(0).unwrap()).collect();
    for &s in &slots[..2] {
        core.reference_prepare(s, &image(&labels, 1)).unwrap();
    }
    let mut rgba = [19; 12];
    assert_eq!(core.reference_render(slots[0], &CAMERA, 0, 1), Err(Status::INVALID_ARGUMENT));
    assert_eq!(core.reference_render(slots[0], &[f32::NAN; 16], 3, 1), Err(Status::INVALID_ARGUMENT));
    let old = core.reference_render(slots[0], &CAMERA, 3, 1).unwrap();
    core.reference_retire(slots[0]).unwrap();
    assert_eq!(core.reference_create(0), Err(Status::REFERENCE_BUDGET));
    assert_eq!(core.reference_read(old, &mut rgba), Err(Status::UNAVAILABLE));
    assert_eq!(rgba, [19; 12]);
    core.reference_stop(old).unwrap();
    assert_eq!(core.reference_render(slots[1], &CAMERA, 3, 1), Err(Status::UNAVAILABLE));
    core.complete();
    assert!(core.reference_create(0).unwrap() > slots[11]);
    let next = core.reference_render(slots[1], &CAMERA, 3, 1).unwrap();
    core.complete();
    assert_eq!(core.reference_read(old, &mut rgba), Err(Status::WRONG_STATE));
    assert_eq!(core.reference_read(next, &mut rgba[..11]), Err(Status::INVALID_ARGUMENT));
    core.reference_read(next, &mut rgba).unwrap();
    assert_ne!(rgba, [19; 12]);
    assert_eq!(core.reference_read(next, &mut rgba), Err(Status::WRONG_STATE));
}

/// As the core does it: a pick in a second pane carries no publication, and a newer generation of that pane's view makes
/// it stale, whatever the first pane's view did.
#[test]
fn a_pick_in_a_second_pane_follows_its_own_view() {
    let labels: Vec<_> = (0..SLOTS as u32).collect();
    for newer in [1, 2] {
        let mut core = FakeCore::new(SIZE);
        core.engine_adopt(&image(&labels, 2)).unwrap();
        let slot = core.reference_create(0).unwrap();
        core.reference_prepare(slot, &image(&labels, 1)).unwrap();
        let (mut input, mut panes) = frame();
        input.publication_generation = 7;
        let id = core.frame_submit_references(&input, &panes, &[0, slot]).unwrap();
        let ticket = core.pick_request(id, SIZE.0 / 2 + 1, 1).unwrap();
        (input.sequence, panes[1].view_generation) = (2, newer);
        core.frame_submit_references(&input, &panes, &[0, slot]).unwrap();
        core.complete();
        let (row, source) = core.pick_poll_reference(ticket).unwrap();
        assert_eq!((row.view, row.publication_generation, source.slot), (2, 0, slot));
        assert_eq!(row.state, if newer == 1 { PICK_READY } else { PICK_STALE });
    }
}

/// Two live panes: the second one's pick names its own set's publication, and an answer that nobody read yet is stale once
/// a frame drew a newer generation of its view.
#[test]
fn a_pick_in_a_second_live_pane_names_its_own_set() {
    let labels: Vec<_> = (0..SLOTS as u32).collect();
    let all = vec![1u8; SLOTS];
    for moved in [false, true] {
        let mut core = FakeCore::new(SIZE);
        core.engine_adopt(&image(&labels, 2)).unwrap();
        let (mut input, mut panes) = frame();
        for (pane, publication) in panes.iter_mut().zip([7, 8]) {
            let ticket = core
                .prepare(&PreparationInput {
                    command: 1,
                    view: pane.view,
                    view_generation: 1,
                    publication_generation: publication,
                    device_epoch: 1,
                    base_revision: 2,
                    visibility: &all,
                    interaction: &all,
                    instances: &labels,
                    input_digest: [0; 32],
                })
                .unwrap();
            core.complete();
            pane.resource_set = core.poll(ticket).unwrap().resource_set;
            core.activate(pane.resource_set, &[0; 32]).unwrap();
        }
        (input.publication_generation, input.resource_set) = (7, panes[0].resource_set);
        let id = core.frame_submit_panes(&input, &panes).unwrap();
        let ticket = core.pick_request(id, SIZE.0 / 2 + 1, 1).unwrap();
        core.complete();
        if moved {
            (input.sequence, panes[1].view_generation, panes[1].resource_set) = (2, 2, 0);
            core.frame_submit_panes(&input, &panes).unwrap();
        }
        let row = core.pick_poll(ticket).unwrap();
        assert_eq!((row.view, row.publication_generation), (2, 8));
        assert_eq!((row.state, row.stale), if moved { (PICK_STALE, PICK_STALE_VIEW) } else { (PICK_READY, 0) });
    }
}

#[test]
fn jumbled_arrays_are_owned_and_loss_requires_fresh_handles() {
    let mut core = FakeCore::on_surface(SIZE);
    let labels: Vec<_> = (0..SLOTS as u32).collect();
    let plain = core.reference_create(0).unwrap();
    core.reference_prepare(plain, &image(&labels, 1)).unwrap();
    let slot = core.reference_create(2).unwrap();
    let mut index = vec![1; PIECES];
    let mut poses = [CAMERA, CAMERA].concat();
    poses[16] = -1.0;
    poses[21] = -1.0;
    fn make<'a>(indices: &'a [i32], poses: &'a [f32], labels: &'a [u32]) -> EngineImage<'a> {
        EngineImage {
            pose: Some(PoseArrays { pose_index: indices, poses, pose_lattice: &[0, -1] }),
            ..image(labels, 1)
        }
    }
    index[0] = 2;
    assert_eq!(core.reference_prepare(slot, &make(&index, &poses, &labels)), Err(Status::INVALID_ARGUMENT));
    index[0] = 1;
    core.reference_prepare(slot, &make(&index, &poses, &labels)).unwrap();
    index.fill(0);
    let mut pixels = [[0; 4]; 2];
    for (i, s) in [plain, slot].into_iter().enumerate() {
        let t = core.reference_render(s, &CAMERA, 1, 1).unwrap();
        core.complete();
        core.reference_read(t, &mut pixels[i]).unwrap();
    }
    assert_ne!(pixels[0], pixels[1]);
    core.remove_device();
    assert_eq!(core.reference_retire(slot), Err(Status::REFERENCE_LOST));
    assert_eq!(core.recover().0, Status::OK);
    assert_eq!(core.reference_render(slot, &CAMERA, 1, 1), Err(Status::REFERENCE_LOST));
    let fresh = core.reference_create(2).unwrap();
    assert_ne!(fresh, slot);
    core.reference_prepare(fresh, &make(&index, &poses, &labels)).unwrap();
}
