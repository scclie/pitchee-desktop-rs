use pitchee_desktop_rs::piano::{NOTES, Synth};

#[test]
fn source_notes_are_the_original_two_octaves_with_equal_tempered_frequencies() {
    assert_eq!(NOTES.len(), 24);
    assert_eq!((NOTES[0].name, NOTES[0].midi), ("F#2", 42));
    assert_eq!((NOTES[23].name, NOTES[23].midi), ("F4", 65));
    assert!((NOTES[3].frequency() - 110.).abs() < 0.000001);
    assert!((NOTES[15].frequency() - 220.).abs() < 0.000001);
}

#[test]
fn held_notes_sustain_release_to_silence_and_can_restart() {
    let mut synth = Synth::default();
    assert!(synth.note_on(15));
    let mut output = vec![0.; 4800];
    synth.render(&mut output, 48000, 1).unwrap();
    assert!(output.iter().any(|sample| sample.abs() > 0.01));
    assert!(synth.active());
    synth.note_off(15);
    let mut release = vec![0.; 960];
    synth.render(&mut release, 48000, 1).unwrap();
    assert!(!synth.active());
    assert!(release[480..].iter().all(|sample| *sample == 0.));
    assert!(synth.note_on(15));
    synth.render(&mut output, 48000, 1).unwrap();
    assert!(output.iter().any(|sample| sample.abs() > 0.01));
}

#[test]
fn restriking_a_ringing_note_preserves_oscillator_phase() {
    let mut synth = Synth::default();
    synth.note_on(15);
    synth.render(&mut [0.; 300], 48000, 1).unwrap();
    synth.note_on(15);
    let mut next = [0.];
    synth.render(&mut next, 48000, 1).unwrap();
    // A3 has completed 1.375 cycles, a phase reset would incorrectly emit zero
    assert!(next[0] > 0.0001 && next[0] < 0.005);
}

#[test]
fn polyphony_is_bounded_and_device_channels_receive_the_same_mono_mix() {
    let mut synth = Synth::default();
    for index in 0..24 {
        assert!(synth.note_on(index));
    }
    assert!(!synth.note_on(24));
    let mut output = vec![0.; 4800 * 2];
    synth.render(&mut output, 44100, 2).unwrap();
    assert!(
        output
            .iter()
            .all(|sample| sample.is_finite() && sample.abs() <= 0.65)
    );
    for frame in output.as_chunks::<2>().0 {
        assert_eq!(frame[0], frame[1]);
    }
    synth.all_off();
    synth.render(&mut output, 44100, 2).unwrap();
    assert!(!synth.active());
    assert!(synth.render(&mut output, 0, 2).is_err());
    assert!(synth.render(&mut [0.; 3], 48000, 2).is_err());
}
