use std::io::{self, ErrorKind};
use std::time::Instant;

use c600_platform::fault::{kind, may_pass, patiently, PATIENCE};

#[test]
fn a_held_file_a_denied_access_and_a_full_disk_are_told_apart() {
    for (error, is, passes) in [
        (ErrorKind::StorageFull, ErrorKind::StorageFull, false),
        (ErrorKind::PermissionDenied, ErrorKind::PermissionDenied, true),
        (ErrorKind::ResourceBusy, ErrorKind::ResourceBusy, true),
        (ErrorKind::NotFound, ErrorKind::NotFound, false),
    ] {
        let error = io::Error::from(error);
        assert_eq!((kind(&error), may_pass(&error)), (is, passes));
    }
    #[cfg(windows)]
    for (code, is) in [
        (5, ErrorKind::PermissionDenied),
        (32, ErrorKind::ResourceBusy),
        (33, ErrorKind::ResourceBusy),
        (112, ErrorKind::StorageFull),
    ] {
        assert_eq!(kind(&io::Error::from_raw_os_error(code)), is, "{code}");
    }
    #[cfg(target_os = "linux")]
    for (code, is) in [(13, ErrorKind::PermissionDenied), (16, ErrorKind::ResourceBusy), (28, ErrorKind::StorageFull)] {
        assert_eq!(kind(&io::Error::from_raw_os_error(code)), is, "{code}");
    }
}

#[test]
fn what_is_held_is_tried_again_for_a_while_and_then_told() {
    let mut tries = 0;
    let done = patiently(|| {
        tries += 1;
        if tries < 4 {
            Err(ErrorKind::ResourceBusy.into())
        } else {
            Ok(tries)
        }
    });
    assert_eq!(done.unwrap(), 4);

    let mut tries = 0;
    let full = patiently(|| -> io::Result<()> {
        tries += 1;
        Err(ErrorKind::StorageFull.into())
    });
    assert_eq!((full.unwrap_err().kind(), tries), (ErrorKind::StorageFull, 1));

    let began = Instant::now();
    let held = patiently(|| -> io::Result<()> { Err(ErrorKind::PermissionDenied.into()) });
    assert_eq!(held.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert!(began.elapsed() >= PATIENCE && began.elapsed() < 4 * PATIENCE);
}
