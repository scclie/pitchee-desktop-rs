use pitchee_desktop_rs::core::{
    Analyzer, AnalyzerOptions, CoreError, Pcm, ProgressStage, ScoreProfile,
};
use std::path::{Path, PathBuf};

fn models() -> PathBuf {
    std::env::var_os("PITCHEE_MODELS_DIR")
        .map(PathBuf::from)
        .expect("run in nix develop, or explicitly set PITCHEE_MODELS_DIR")
}

fn library() -> PathBuf {
    std::env::var_os("PITCHEE_CORE_LIBRARY")
        .map(PathBuf::from)
        .expect("run in nix develop, or explicitly set PITCHEE_CORE_LIBRARY")
}

#[test]
fn invalid_library_returns_error() {
    assert!(Analyzer::with_library_path(Path::new("/nonexistent/pitchee.so"), &models()).is_err());
}

#[test]
fn invalid_models_return_error() {
    assert!(
        Analyzer::with_library_path(&library(), Path::new("/nonexistent/pitchee-models")).is_err()
    );
}

#[test]
fn valid_library_and_all_models_load() {
    Analyzer::new(&models()).expect("real Core and all six ONNX models must initialize");
    Analyzer::new_with_options(&models(), AnalyzerOptions::android_defaults())
        .expect("opt-in Android options initialize the same pinned models");
}

#[test]
fn generated_pcm_silence_has_empty_vad_and_both_profile_rejections_with_progress() {
    let samples = vec![0.0; 48000 * 3];
    let pcm = Pcm::new(&samples, 48000, 3).unwrap();
    let caller = std::thread::current().id();
    for options in [
        AnalyzerOptions::legacy(),
        AnalyzerOptions::android_defaults(),
    ] {
        let mut analyzer = Analyzer::new_with_options(&models(), options).unwrap();
        assert!(analyzer.detect_vad(pcm).unwrap().is_empty());
        for profile in [ScoreProfile::Feminization, ScoreProfile::Masculinization] {
            let mut events = Vec::new();
            let result = analyzer.analyze_pcm(
                pcm,
                profile,
                Some(&mut |event| {
                    assert_eq!(std::thread::current().id(), caller);
                    events.push(event);
                }),
            );
            eprintln!(
                "generated PCM silence {options:?} {profile:?}: {result:?}, {} events",
                events.len()
            );
            assert!(matches!(result, Err(CoreError::Status { code: 5, .. })));
            assert_eq!(events.first().unwrap().stage, ProgressStage::LoadingAudio);
            assert!(
                events
                    .iter()
                    .any(|e| e.stage == ProgressStage::ResamplingAudio)
            );
            assert!(
                events
                    .iter()
                    .any(|e| e.stage == ProgressStage::DetectingSpeech)
            );
            assert!(
                events
                    .iter()
                    .all(|e| e.fraction.is_finite() && (0.0..=1.0).contains(&e.fraction))
            );
            assert!(analyzer.detect_vad(pcm).unwrap().is_empty());
        }
    }
}

#[test]
fn interior_nul_paths_return_error() {
    let nul = Path::new("/invalid\0path");
    assert!(Analyzer::with_library_path(nul, &models()).is_err());
    assert!(Analyzer::with_library_path(&library(), nul).is_err());
    let mut analyzer = Analyzer::new(&models()).expect("Core initialization");
    assert!(analyzer.analyze_wav(nul).is_err());
}

#[test]
fn missing_wav_returns_error_and_analyzer_remains_usable() {
    let options = AnalyzerOptions::new(3, 80.0, 420.0, 0.7).unwrap();
    let mut analyzer = Analyzer::new_with_options(&models(), options).expect("Core initialization");
    for profile in [ScoreProfile::Feminization, ScoreProfile::Masculinization] {
        assert!(
            analyzer
                .analyze_wav_with_profile(Path::new("/nonexistent/pitchee.wav"), profile)
                .is_err()
        );
    }
}

#[test]
fn options_aware_native_worker_correlates_both_profile_errors() {
    use pitchee_desktop_rs::worker::{AnalysisError, AnalysisWorker};
    use std::time::{Duration, Instant};
    let options = AnalyzerOptions::new(3, 80.0, 420.0, 0.7).unwrap();
    let mut worker = AnalysisWorker::start_with_options(models(), options).unwrap();
    for profile in [ScoreProfile::Feminization, ScoreProfile::Masculinization] {
        let path = PathBuf::from("/nonexistent/pitchee.wav");
        let id = worker.submit_with_profile(path.clone(), profile).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let done = loop {
            if let Some(done) = worker.try_recv().unwrap() {
                break done;
            }
            assert!(Instant::now() < deadline, "native initialization timed out");
            std::thread::yield_now();
        };
        assert_eq!((done.id, done.path, done.profile), (id, path, profile));
        assert!(matches!(done.result, Err(AnalysisError::Inference(_))));
    }
}

#[test]
fn silent_float32_wav_is_no_speech_not_a_successful_score() {
    let root = if Path::new("/tmp/opencode").is_dir() {
        PathBuf::from("/tmp/opencode")
    } else {
        std::env::temp_dir()
    };
    let path = root.join(format!("pitchee-silence-{}.wav", std::process::id()));
    let samples = 48_000_u32;
    let data_size = samples * 4;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&3_u16.to_le_bytes()); // format tag: IEEE Float32
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&48_000_u32.to_le_bytes());
    wav.extend_from_slice(&192_000_u32.to_le_bytes());
    wav.extend_from_slice(&4_u16.to_le_bytes());
    wav.extend_from_slice(&32_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    wav.resize(wav.len() + data_size as usize, 0);
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    file.write_all(&wav).unwrap();
    drop(file);
    let options = AnalyzerOptions::new(3, 80.0, 420.0, 0.7).unwrap();
    let mut analyzer = Analyzer::new_with_options(&models(), options).expect("Core initialization");
    let results = [ScoreProfile::Feminization, ScoreProfile::Masculinization]
        .map(|profile| (profile, analyzer.analyze_wav_with_profile(&path, profile)));
    for profile in [ScoreProfile::Feminization, ScoreProfile::Masculinization] {
        let mut events = Vec::new();
        let result = analyzer.analyze_wav_with_progress(
            &path,
            profile,
            Some(&mut |event| events.push(event)),
        );
        assert_eq!(events.first().unwrap().stage, ProgressStage::LoadingAudio);
        assert!(
            events
                .iter()
                .any(|e| e.stage == ProgressStage::DetectingSpeech)
        );
        assert!(matches!(result, Err(CoreError::Status { code: 5, .. })));
    }
    std::fs::remove_file(&path).unwrap();
    for (profile, result) in results {
        eprintln!("Actual silence rejection for {profile:?} (not speech inference): {result:?}");
        assert!(
            matches!(result, Err(CoreError::Status { code: 5, .. })),
            "expected NO_SPEECH for silence, got {result:?}"
        );
    }
}

#[test]
fn real_speech_wav_when_explicitly_provided() {
    let Some(wav) = std::env::var_os("PITCHEE_TEST_WAV") else {
        eprintln!(
            "SKIPPED real speech inference: PITCHEE_TEST_WAV is not provided; model loading is not speech inference"
        );
        return;
    };
    let mut analyzer = Analyzer::new(&models()).expect("Core initialization");
    let json = analyzer
        .analyze_wav(Path::new(&wav))
        .expect("real speech inference");
    let result: serde_json::Value = serde_json::from_str(&json).expect("Core must return JSON");
    assert!(result.is_object(), "expected a JSON object, got {json}");
    assert_eq!(result["score_profile"], "feminization");
    assert!(
        result["vad"]["speech_seconds"]
            .as_f64()
            .is_some_and(|s| s > 0.0),
        "fixture must contain usable speech: {json}"
    );
    for score in [
        &result["vfp"]["vfp_standard_score"],
        &result["naturalness"]["score"],
        &result["composite"]["final_score"],
    ] {
        assert!(
            score.as_f64().is_some_and(|s| (0.0..=100.0).contains(&s)),
            "invalid or missing score: {json}"
        );
    }
    eprintln!("Actual Core JSON: {json}");
}
