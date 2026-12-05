use libloading::Library;
use pitchee_desktop_rs::core::{
    Analyzer, AnalyzerOptions, CallbackError, CoreError, Pcm, ProgressStage, ScoreProfile,
    VadInterval,
};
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
    let freed =
        unsafe { library.get::<unsafe extern "C" fn() -> i32>(b"fixture_freed\0") }.unwrap();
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

    let mode = unsafe { library.get::<unsafe extern "C" fn(i32)>(b"fixture_mode\0") }.unwrap();
    let layout =
        unsafe { library.get::<unsafe extern "C" fn(i32) -> usize>(b"fixture_layout\0") }.unwrap();
    for (index, expected) in [4, 32, 8, 0, 8, 16, 24, 16, 8, 0, 8]
        .into_iter()
        .enumerate()
    {
        assert_eq!(unsafe { layout(index as i32) }, expected);
    }
    let expect = unsafe {
        library.get::<unsafe extern "C" fn(*const f32, usize, i32, i32, i32)>(b"fixture_expect\0")
    }
    .unwrap();
    let calls =
        unsafe { library.get::<unsafe extern "C" fn() -> i32>(b"fixture_calls\0") }.unwrap();
    let before = unsafe { calls() };
    for (samples, rate, channels) in [
        (&[][..], 16000, 1),
        (&[0.0][..], 0, 1),
        (&[0.0][..], u32::MAX, 1),
        (&[0.0][..], 16000, 0),
        (&[0.0][..], 16000, u32::MAX),
        (&[0.0][..], 16000, 2),
        (&[f32::NAN][..], 16000, 1),
        (&[f32::INFINITY][..], 16000, 1),
        (&[1.01][..], 16000, 1),
        (&[-1.01][..], 16000, 1),
    ] {
        let result = Pcm::new(samples, rate, channels)
            .map(|pcm| alternate.analyze_pcm(pcm, ScoreProfile::Feminization, None));
        assert!(result.is_err());
    }
    assert_eq!(unsafe { calls() }, before);
    let data = [-1.0, 0.0, 1.0, -0.5, 0.5, 0.0];
    let pcm = Pcm::new(&data, 44100, 3).unwrap();
    let caller = std::thread::current().id();
    let borrowed = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut callback = |event| {
        assert_eq!(std::thread::current().id(), caller);
        borrowed.borrow_mut().push(event);
    };
    for profile in [ScoreProfile::Feminization, ScoreProfile::Masculinization] {
        unsafe {
            expect(data.as_ptr(), 6, 44100, 3, profile as i32);
            mode(0);
        }
        assert_eq!(
            alternate.analyze_pcm(pcm, profile, None).unwrap(),
            "{\"fixture\":true}"
        );
        alternate
            .analyze_pcm(pcm, profile, Some(&mut callback))
            .unwrap();
    }
    let stages = [
        ProgressStage::LoadingAudio,
        ProgressStage::ResamplingAudio,
        ProgressStage::AnalyzingF0,
        ProgressStage::DetectingSpeech,
        ProgressStage::PreparingVfpWindows,
        ProgressStage::ExtractingVfpEmbeddings,
        ProgressStage::ClassifyingVfpWindows,
        ProgressStage::PreparingNaturalnessWindows,
        ProgressStage::ExtractingNaturalnessEmbeddings,
        ProgressStage::ScoringNaturalnessWindows,
        ProgressStage::CalculatingScores,
        ProgressStage::SerializingResult,
        ProgressStage::Completed,
        ProgressStage::PreparingVoiceHealth,
        ProgressStage::ExtractingVoiceHealthEmbeddings,
        ProgressStage::ScoringVoiceHealth,
    ];
    {
        let events = borrowed.borrow();
        assert_eq!(events.len(), 36);
        for (event, stage) in events[..16].iter().zip(stages) {
            assert_eq!(event.stage, stage);
            assert_eq!(
                (event.completed, event.total, event.fraction),
                (u64::MAX, u64::MAX - 1, 0.25)
            );
        }
        assert_eq!(events[16].stage, ProgressStage::Unknown(-123));
        assert_eq!(
            (events[16].completed, events[16].total, events[16].fraction),
            (0, 0, 0.0)
        );
        assert_eq!(events[17].fraction, 1.0);
    }
    alternate
        .analyze_wav_with_progress(
            Path::new("progress"),
            ScoreProfile::Feminization,
            Some(&mut callback),
        )
        .unwrap();
    assert_eq!(borrowed.borrow().len(), 54);
    for (value, error) in [
        (1, CallbackError::NullProgress),
        (2, CallbackError::InvalidFraction),
        (3, CallbackError::InvalidFraction),
        (4, CallbackError::InvalidFraction),
        (9, CallbackError::NullProgress),
        (19, CallbackError::InvalidFraction),
        (20, CallbackError::InvalidFraction),
    ] {
        unsafe {
            mode(value);
        }
        let before = unsafe { freed() };
        let mut count = 0;
        let result = alternate.analyze_pcm(
            pcm,
            ScoreProfile::Masculinization,
            Some(&mut |_| count += 1),
        );
        assert!(matches!(result, Err(CoreError::Callback(actual)) if actual == error));
        assert_eq!(count, 0);
        assert_eq!(unsafe { freed() }, before + 1);
    }
    unsafe {
        mode(8);
    }
    let mut count = 0;
    assert!(matches!(
        alternate.analyze_pcm(
            pcm,
            ScoreProfile::Masculinization,
            Some(&mut |_| count += 1)
        ),
        Err(CoreError::Callback(CallbackError::NullProgress))
    ));
    assert_eq!(count, 1);
    for value in [0, 5, 6, 7, 21, 22] {
        unsafe {
            mode(value);
        }
        let before = unsafe { freed() };
        let mut count = 0;
        let mut panic_callback = |_| {
            count += 1;
            panic!("callback fixture panic");
        };
        assert!(matches!(
            alternate.analyze_pcm(
                pcm,
                ScoreProfile::Masculinization,
                Some(&mut panic_callback)
            ),
            Err(CoreError::Callback(CallbackError::Panic))
        ));
        assert_eq!(count, 1);
        assert_eq!(
            unsafe { freed() },
            before + i32::from(value != 6 && value != 22)
        );
    }
    unsafe {
        mode(0);
    }
    let before = unsafe { freed() };
    let mut count = 0;
    assert!(matches!(
        alternate.analyze_wav_with_progress(
            Path::new("progress"),
            ScoreProfile::Feminization,
            Some(&mut |_| {
                count += 1;
                panic!("WAV callback panic");
            })
        ),
        Err(CoreError::Callback(CallbackError::Panic))
    ));
    assert_eq!(count, 1);
    assert_eq!(unsafe { freed() }, before + 1);
    struct PanicOnDrop {
        dropped: std::sync::Arc<std::sync::atomic::AtomicBool>,
        observed_frees: std::sync::Arc<std::sync::atomic::AtomicI32>,
        freed: unsafe extern "C" fn() -> i32,
    }
    impl Drop for PanicOnDrop {
        fn drop(&mut self) {
            self.observed_frees.store(
                unsafe { (self.freed)() },
                std::sync::atomic::Ordering::SeqCst,
            );
            self.dropped
                .store(true, std::sync::atomic::Ordering::SeqCst);
            panic!("panic payload destructor");
        }
    }
    let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observed_frees = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(-1));
    let before = unsafe { freed() };
    assert!(matches!(
        alternate.analyze_pcm(
            pcm,
            ScoreProfile::Masculinization,
            Some(&mut |_| std::panic::panic_any(PanicOnDrop {
                dropped: dropped.clone(),
                observed_frees: observed_frees.clone(),
                freed: *freed
            }))
        ),
        Err(CoreError::Callback(CallbackError::Panic))
    ));
    assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(
        observed_frees.load(std::sync::atomic::Ordering::SeqCst),
        before + 1
    );
    assert_eq!(unsafe { freed() }, before + 1);
    for (value, expected) in [
        (5, "status"),
        (6, "null"),
        (7, "utf8"),
        (21, "status"),
        (22, "status"),
    ] {
        unsafe {
            mode(value);
        }
        let before = unsafe { freed() };
        let result = alternate.analyze_pcm(pcm, ScoreProfile::Masculinization, None);
        assert!(match expected {
            "status" => matches!(result, Err(CoreError::Status { code: 7, .. })),
            "null" => matches!(result, Err(CoreError::UnexpectedNull("PCM analysis"))),
            _ => matches!(result, Err(CoreError::InvalidUtf8(_))),
        });
        assert_eq!(
            unsafe { freed() },
            before + i32::from(value != 6 && value != 22)
        );
    }
    unsafe {
        mode(0);
    }
    assert_eq!(
        alternate.detect_vad(pcm).unwrap(),
        vec![
            VadInterval {
                start_seconds: 3.25,
                end_seconds: 4.5
            },
            VadInterval {
                start_seconds: 1.0,
                end_seconds: 2.0
            }
        ]
    );
    unsafe {
        mode(10);
    }
    assert!(alternate.detect_vad(pcm).unwrap().is_empty());
    for (value, expected) in [
        (11, CallbackError::NullVadInterval),
        (12, CallbackError::InvalidVadInterval),
        (13, CallbackError::InvalidVadInterval),
        (14, CallbackError::InvalidVadInterval),
        (15, CallbackError::InvalidVadInterval),
        (17, CallbackError::NullVadInterval),
        (18, CallbackError::InvalidVadInterval),
    ] {
        unsafe {
            mode(value);
        }
        assert!(
            matches!(alternate.detect_vad(pcm), Err(CoreError::Callback(actual)) if actual == expected)
        );
    }
    unsafe {
        mode(16);
    }
    assert!(matches!(
        alternate.detect_vad(pcm),
        Err(CoreError::Status { code: 7, .. })
    ));
    unsafe {
        mode(0);
    }
    assert_eq!(alternate.detect_vad(pcm).unwrap().len(), 2);
    alternate
        .analyze_pcm(pcm, ScoreProfile::Masculinization, None)
        .unwrap();
    alternate.analyze_wav(Path::new("valid")).unwrap();
}
