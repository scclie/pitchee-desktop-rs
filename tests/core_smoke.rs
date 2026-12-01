use pitchee_desktop::core::{Analyzer, CoreError};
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
    let mut analyzer = Analyzer::new(&models()).expect("Core initialization");
    for _ in 0..2 {
        assert!(
            analyzer
                .analyze_wav(Path::new("/nonexistent/pitchee.wav"))
                .is_err()
        );
    }
}

#[test]
fn silent_float32_wav_is_no_speech_not_a_successful_score() {
    // silence checks the error path; it says nothing about speech inference.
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
    let mut analyzer = Analyzer::new(&models()).expect("Core initialization");
    let result = analyzer.analyze_wav(&path);
    std::fs::remove_file(&path).unwrap();
    eprintln!("Actual silence rejection (not speech inference): {result:?}");
    assert!(
        matches!(result, Err(CoreError::Status { code: 5, .. })),
        "expected NO_SPEECH for silence, got {result:?}"
    );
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
