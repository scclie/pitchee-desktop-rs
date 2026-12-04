use libloading::Library;
use pitchee_desktop_rs::core::{Analyzer, AnalyzerOptions, CoreError, ScoreProfile};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

struct FixtureDir(PathBuf);
impl Drop for FixtureDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove this test's temporary fixtures");
    }
}

#[test]
fn malformed_abi_responses_preserve_ownership_and_return_errors() {
    let root = if Path::new("/tmp/opencode").is_dir() {
        PathBuf::from("/tmp/opencode")
    } else {
        std::env::temp_dir()
    };
    let path = root.join(format!("pitchee-core-ffi-{}", std::process::id()));
    std::fs::create_dir(&path).expect("create unique fixture directory");
    let dir = FixtureDir(path);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/core_abi_fixture.c");
    let library_path = dir.0.join("fixture.so");
    let missing_symbol_path = dir.0.join("missing-symbol.so");
    for (output, missing_symbol) in [(&library_path, false), (&missing_symbol_path, true)] {
        let mut compiler = Command::new("cc");
        compiler.args(["-shared", "-fPIC", "-Wall", "-Wextra", "-Werror"]);
        compiler.arg("-I").arg(
            std::env::var_os("PITCHEE_CORE_INCLUDE_DIR")
                .expect("pinned Core headers from nix develop"),
        );
        if missing_symbol {
            compiler.arg("-DOMIT_STRING_FREE");
        }
        let output = compiler
            .arg(&source)
            .arg("-o")
            .arg(output)
            .output()
            .expect("C compiler in nix develop");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert!(matches!(
        Analyzer::with_library_path(&missing_symbol_path, Path::new("ok")),
        Err(CoreError::Library(_))
    ));

    // SAFETY: this test compiled this exact fixture and owns its lifetime
    let library = unsafe { Library::new(&library_path) }.unwrap();
    let destroyed =
        unsafe { library.get::<unsafe extern "C" fn() -> i32>(b"fixture_destroyed\0") }.unwrap();
    let freed =
        unsafe { library.get::<unsafe extern "C" fn() -> i32>(b"fixture_freed\0") }.unwrap();

    assert!(matches!(
        Analyzer::with_library_path(&library_path, Path::new("null-init")),
        Err(CoreError::UnexpectedNull("initialization"))
    ));
    assert!(matches!(
        Analyzer::with_library_path(&library_path, Path::new("error-init")),
        Err(CoreError::Status { code: 4, .. })
    ));
    assert_eq!(
        unsafe { destroyed() },
        1,
        "error initialization handle must be destroyed"
    );

    let mut analyzer = Analyzer::with_library_path(&library_path, Path::new("ok")).unwrap();
    assert!(matches!(
        analyzer.analyze_wav(Path::new("null-json")),
        Err(CoreError::UnexpectedNull("WAV analysis"))
    ));
    assert_eq!(unsafe { freed() }, 0);
    assert!(matches!(
        analyzer.analyze_wav(Path::new("invalid-utf8")),
        Err(CoreError::InvalidUtf8(_))
    ));
    assert_eq!(
        unsafe { freed() },
        1,
        "invalid UTF-8 still frees Core's string"
    );
    match analyzer.analyze_wav(Path::new("error-json")) {
        Err(CoreError::Status {
            code: 7, message, ..
        }) => assert_eq!(message.len(), 4096),
        other => panic!("expected bounded nonzero-status diagnostic, got {other:?}"),
    }
    assert_eq!(
        unsafe { freed() },
        2,
        "nonzero status still frees a returned string"
    );
    assert_eq!(
        analyzer.analyze_wav(Path::new("valid")).unwrap(),
        "{\"fixture\":true}"
    );
    assert_eq!(
        unsafe { freed() },
        3,
        "success copies then frees Core's string"
    );
    drop(analyzer);
    assert_eq!(
        unsafe { destroyed() },
        2,
        "successful analyzer is destroyed once"
    );
    drop(library);
    let mut sole_owner = Analyzer::with_library_path(&library_path, Path::new("ok")).unwrap();
    assert_eq!(
        sole_owner.analyze_wav(Path::new("valid")).unwrap(),
        "{\"fixture\":true}"
    );
    drop(sole_owner);

    let library = unsafe { Library::new(&library_path) }.unwrap();
    let created =
        unsafe { library.get::<unsafe extern "C" fn() -> i32>(b"fixture_created\0") }.unwrap();
    for (symbol, profile) in [
        (
            b"fixture_feminization\0".as_slice(),
            ScoreProfile::Feminization,
        ),
        (
            b"fixture_masculinization\0".as_slice(),
            ScoreProfile::Masculinization,
        ),
    ] {
        let value = unsafe { library.get::<unsafe extern "C" fn() -> i32>(symbol) }.unwrap();
        assert_eq!(unsafe { value() }, profile as i32);
    }
    let before = unsafe { created() };
    let invalid = AnalyzerOptions::new(0, 75.0, 350.0, 0.9).map(|options| {
        Analyzer::with_library_path_and_options(&library_path, Path::new("alternate"), options)
    });
    assert!(invalid.is_err());
    assert_eq!(unsafe { created() }, before);
    let options = AnalyzerOptions::new(7, 80.0, 420.0, 0.7).unwrap();
    let mut alternate =
        Analyzer::with_library_path_and_options(&library_path, Path::new("alternate"), options)
            .unwrap();
    for (path, profile) in [
        ("valid", ScoreProfile::Feminization),
        ("masculine", ScoreProfile::Masculinization),
        ("valid", ScoreProfile::Feminization),
    ] {
        assert_eq!(
            alternate
                .analyze_wav_with_profile(Path::new(path), profile)
                .unwrap(),
            "{\"fixture\":true}"
        );
    }
    assert_eq!(unsafe { created() }, before + 1);
}
