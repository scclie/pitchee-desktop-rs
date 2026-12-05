use pitchee_desktop_rs::core::{Pcm, PcmError};

#[test]
fn rejects_invalid_pcm_before_native_execution() {
    assert_eq!(Pcm::new(&[], 16000, 1).unwrap_err(), PcmError::Empty);
    for rate in [0, i32::MAX as u32 + 1, u32::MAX] {
        assert_eq!(Pcm::new(&[0.0], rate, 1).unwrap_err(), PcmError::SampleRate);
    }
    for channels in [0, i32::MAX as u32 + 1, u32::MAX] {
        assert_eq!(
            Pcm::new(&[0.0], 16000, channels).unwrap_err(),
            PcmError::Channels
        );
    }
    assert_eq!(
        Pcm::new(&[0.0; 5], 48000, 3).unwrap_err(),
        PcmError::PartialFrame
    );
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.001, 1.001] {
        assert_eq!(Pcm::new(&[value], 16000, 1).unwrap_err(), PcmError::Sample);
    }
    for channels in [1, 2, 3, 6] {
        let data = [-1.0, 0.0, 1.0, -0.5, 0.5, 0.0];
        let pcm = Pcm::new(&data, 44100, channels).unwrap();
        assert_eq!(pcm.samples().as_ptr(), data.as_ptr());
        assert_eq!(pcm.samples().len(), 6);
        assert_eq!(pcm.sample_rate(), 44100);
        assert_eq!(pcm.channels(), channels as i32);
    }
}
