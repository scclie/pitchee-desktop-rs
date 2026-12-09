use pitchee_desktop_rs::core::{Analyzer, Pcm};
use std::{path::Path, process::Command};

#[test]
fn live_callbacks_copy_borrowed_frames_and_reject_invalid_native_values() {
    let dir = tempfile::Builder::new()
        .prefix("pitchee-live-ffi-")
        .tempdir_in("/tmp/opencode")
        .unwrap();
    let library = dir.path().join("fixture.so");
    let output = Command::new("cc")
        .args(["-shared", "-fPIC", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(std::env::var_os("PITCHEE_CORE_INCLUDE_DIR").unwrap())
        .args([
            "tests/fixtures/core_abi_fixture.c",
            "tests/fixtures/core_live_fixture.c",
            "-o",
        ])
        .arg(&library)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut analyzer = Analyzer::with_library_path(&library, Path::new("ok")).unwrap();
    let mut live = analyzer.realtime(30.).unwrap();
    let output = live
        .process(Pcm::new(&[0.25; 512], 16000, 1).unwrap())
        .unwrap();
    assert_eq!(output.pitch.len(), 1);
    assert_eq!(output.pitch[0].hz, Some(220.));
    assert_eq!(output.spectrum.unwrap().magnitudes, [-20., -40.]);
    assert!(
        live.process(Pcm::new(&[-0.75; 512], 16000, 1).unwrap())
            .is_err()
    );
    assert!(
        live.process(Pcm::new(&[0.25; 512], 48000, 1).unwrap())
            .is_err()
    );
    drop(live);
    assert!(analyzer.realtime(f64::NAN).is_err());
}
