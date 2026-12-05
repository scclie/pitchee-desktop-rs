use pitchee_desktop_rs::{
    playback::{Playback, PlaybackCursor},
    recording::Recording,
};
use std::sync::Arc;

fn audio(samples: Vec<f32>, rate: u32, channels: u16) -> Arc<Recording> {
    Arc::new(Recording {
        samples,
        sample_rate: rate,
        channels,
    })
}

#[test]
fn output_cursor_preserves_stereo_and_fills_end_with_silence() {
    let mut cursor = PlaybackCursor::new(audio(vec![0.25, -0.5, 1., -1.], 2, 2)).unwrap();
    let mut output = [9.; 8];
    cursor.render(&mut output, 2, 2).unwrap();
    assert_eq!(output, [0.25, -0.5, 1., -1., 0., 0., 0., 0.]);
    assert!(cursor.finished());
    assert_eq!(cursor.frame(), 2);
}

#[test]
fn device_rate_conversion_is_only_for_playback_and_does_not_change_source() {
    let recording = audio(vec![0., 1.], 2, 1);
    let mut cursor = PlaybackCursor::new(Arc::clone(&recording)).unwrap();
    let mut output = [0.; 8];
    cursor.render(&mut output, 4, 2).unwrap();
    assert_eq!(output, [0., 0., 0.5, 0.5, 1., 1., 1., 1.]);
    assert_eq!(recording.samples, [0., 1.]);
    assert!(cursor.finished());
}

#[test]
fn seek_clamps_and_stereo_downmix_uses_complete_frames() {
    let mut cursor = PlaybackCursor::new(audio(vec![1., -1., 0.5, 0.5], 2, 2)).unwrap();
    let mut output = [9.; 2];
    cursor.render(&mut output, 2, 1).unwrap();
    assert_eq!(output, [0., 0.5]);
    cursor.seek(1);
    cursor.render(&mut output, 2, 1).unwrap();
    assert_eq!(output, [0.5, 0.]);
    cursor.seek(u64::MAX);
    assert!(cursor.finished());
    assert_eq!(cursor.frame(), 2);
}

#[test]
fn constructing_pausing_and_seeking_a_player_never_opens_output() {
    let mut player = Playback::new(audio(vec![0.; 100], 100, 1)).unwrap();
    player.seek_seconds(0.5);
    player.pause();
    assert!(!player.status().playing);
    assert!(!player.status().opened);
    assert_eq!(player.status().position_seconds, 0.5);
    player.release_output();
    assert_eq!(player.status().position_seconds, 0.5);
    assert!(!player.status().opened);
    player.seek_seconds(f64::NAN);
    assert_eq!(player.status().position_seconds, 0.5);
    player.seek_seconds(100.);
    assert_eq!(player.status().position_seconds, 1.);
}

#[test]
fn invalid_audio_and_output_frames_are_rejected_without_partial_writes() {
    assert!(Playback::new(audio(vec![f32::NAN], 100, 1)).is_err());
    let mut cursor = PlaybackCursor::new(audio(vec![0.25], 100, 1)).unwrap();
    let mut output = [9.; 3];
    assert!(cursor.render(&mut output, 100, 2).is_err());
    assert_eq!(output, [9.; 3]);
    assert_eq!(cursor.frame(), 0);
}

#[test]
fn integer_output_formats_encode_silence_and_endpoints() {
    let recording = audio(vec![-1., 0., 1.], 3, 1);
    let mut signed = [1_i16; 4];
    let mut unsigned = [1_u16; 4];
    PlaybackCursor::new(Arc::clone(&recording))
        .unwrap()
        .render(&mut signed, 3, 1)
        .unwrap();
    PlaybackCursor::new(recording)
        .unwrap()
        .render(&mut unsigned, 3, 1)
        .unwrap();
    assert_eq!(signed, [i16::MIN, 0, i16::MAX, 0]);
    assert_eq!(unsigned, [0, 32768, u16::MAX, 32768]);
}
