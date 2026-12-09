//! one assessment owns capture and native inference on the same background thread
use crate::{
    audio::{AudioError, Capture, CaptureStatus, CaptureWindow},
    core::{Analyzer, AnalyzerOptions, Pcm, Progress, ScoreProfile, VadInterval},
    recording::Recording,
    result::AnalysisResult,
    speech::{AssessmentPolicy, SpeechIntervalTracker},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug)]
pub enum SessionState {
    Starting,
    Recording { elapsed: f64, speech: f64 },
    Finalizing,
    Analyzing(Option<Progress>),
    Saving,
    Complete(AnalysisResult),
    Error(String),
    Cancelled,
}

impl SessionState {
    pub fn is_finished(&self) -> bool {
        matches!(self, Self::Complete(_) | Self::Error(_) | Self::Cancelled)
    }
}

pub struct Session {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<SessionState>,
    audio: Mutex<Option<Arc<Recording>>>,
    saved: Mutex<HistorySave>,
    meter: Mutex<Option<crate::audio::CaptureMeter>>,
    command: AtomicU8,
}

#[derive(Default)]
struct HistorySave {
    status: Option<Result<String, String>>,
    busy: bool,
    timestamp_ms: Option<u64>,
    published: Option<(crate::history::HistoryStore, String)>,
}

fn now_ms() -> Result<u64, String> {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    u64::try_from(millis).map_err(|e| e.to_string())
}

fn save_completed(shared: &Shared, result: &AnalysisResult, history: crate::history::HistoryStore) {
    let (timestamp, pending) = {
        let mut save = shared.saved.lock().unwrap_or_else(|e| e.into_inner());
        save.busy = true;
        if save.timestamp_ms.is_none() {
            save.timestamp_ms = now_ms().ok();
        }
        (save.timestamp_ms, save.published.clone())
    };
    let (history, mut published) = pending.map_or((history, None), |(store, id)| (store, Some(id)));
    let saved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let timestamp = timestamp.ok_or("recording timestamp is unavailable")?;
        let audio = shared
            .audio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or("recording is unavailable")?;
        history
            .append_retrying(result, &audio, timestamp, &mut published)
            .map(|entry| entry.id)
            .map_err(|e| e.to_string())
    }))
    .unwrap_or_else(|_| Err("History worker stopped unexpectedly".into()));
    let mut save = shared.saved.lock().unwrap_or_else(|e| e.into_inner());
    save.published = published.map(|id| (history, id));
    save.status = Some(saved);
    save.busy = false;
}

impl Shared {
    fn set(&self, state: SessionState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
    }

    fn cancelled(&self) -> bool {
        self.command.load(Ordering::Acquire) == 2
    }
}

impl Session {
    /// only an explicit user record action should call this, initialization precedes microphone access
    pub fn start(
        models: PathBuf,
        options: AnalyzerOptions,
        profile: ScoreProfile,
    ) -> std::io::Result<Self> {
        Self::spawn(
            move || Analyzer::new_with_options(&models, options).map_err(|e| e.to_string()),
            Capture::start_assessment,
            profile,
        )
    }

    pub fn start_with_history(
        models: PathBuf,
        options: AnalyzerOptions,
        profile: ScoreProfile,
        history: Option<crate::history::HistoryStore>,
    ) -> std::io::Result<Self> {
        Self::job_with_history(
            move || Analyzer::new_with_options(&models, options).map_err(|e| e.to_string()),
            None,
            history,
            move |shared, analyzer| {
                run(
                    shared,
                    analyzer,
                    Capture::start_assessment().map_err(|e| e.to_string())?,
                    profile,
                )
            },
        )
    }

    /// retries an accepted recording without opening input or rerunning the speech gate
    pub fn retry(
        models: PathBuf,
        options: AnalyzerOptions,
        profile: ScoreProfile,
        audio: Arc<Recording>,
    ) -> std::io::Result<Self> {
        Self::retry_with_history(models, options, profile, audio, None)
    }

    pub fn retry_with_history(
        models: PathBuf,
        options: AnalyzerOptions,
        profile: ScoreProfile,
        audio: Arc<Recording>,
        history: Option<crate::history::HistoryStore>,
    ) -> std::io::Result<Self> {
        Self::job_with_history(
            move || Analyzer::new_with_options(&models, options).map_err(|e| e.to_string()),
            Some(audio),
            history,
            move |shared, analyzer| {
                let audio = shared
                    .audio
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
                    .ok_or("recording is unavailable")?;
                shared.set(SessionState::Analyzing(None));
                analyzer
                    .analyze(&audio, profile, &mut |event| {
                        if !shared.cancelled() {
                            shared.set(SessionState::Analyzing(Some(event)));
                        }
                    })
                    .map(Some)
            },
        )
    }

    fn spawn<A, C, F, G>(analyzer: F, capture: G, profile: ScoreProfile) -> std::io::Result<Self>
    where
        A: Inference + 'static,
        C: Input + 'static,
        F: FnOnce() -> Result<A, String> + Send + 'static,
        G: FnOnce() -> Result<C, AudioError> + Send + 'static,
    {
        Self::job(analyzer, None, move |shared, analyzer| {
            let capture = capture().map_err(|e| e.to_string())?;
            run(shared, analyzer, capture, profile)
        })
    }

    fn job<A, F, J>(analyzer: F, audio: Option<Arc<Recording>>, job: J) -> std::io::Result<Self>
    where
        A: Inference + 'static,
        F: FnOnce() -> Result<A, String> + Send + 'static,
        J: FnOnce(&Shared, &mut A) -> Result<Option<AnalysisResult>, String> + Send + 'static,
    {
        Self::job_with_history(analyzer, audio, None, job)
    }

    fn job_with_history<A, F, J>(
        analyzer: F,
        audio: Option<Arc<Recording>>,
        history: Option<crate::history::HistoryStore>,
        job: J,
    ) -> std::io::Result<Self>
    where
        A: Inference + 'static,
        F: FnOnce() -> Result<A, String> + Send + 'static,
        J: FnOnce(&Shared, &mut A) -> Result<Option<AnalysisResult>, String> + Send + 'static,
    {
        let shared = Arc::new(Shared {
            state: Mutex::new(SessionState::Starting),
            audio: Mutex::new(audio),
            saved: Mutex::new(HistorySave::default()),
            meter: Mutex::new(None),
            command: AtomicU8::new(0),
        });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("pitchee-recording".into())
            .spawn(move || {
                // factories cross threads, neither the stream nor the analyzer does
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut analyzer = analyzer()?;
                    if worker.cancelled() {
                        return Ok(None);
                    }
                    let result = job(&worker, &mut analyzer)?;
                    if result.is_some() {
                        worker
                            .saved
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .timestamp_ms = now_ms().ok();
                    }
                    if let Some(result) = &result
                        && let Some(history) = &history
                        && !worker.cancelled()
                    {
                        worker.set(SessionState::Saving);
                        save_completed(&worker, result, history.clone());
                    }
                    Ok(result)
                }));
                worker.set(if worker.cancelled() {
                    worker
                        .audio
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take();
                    SessionState::Cancelled
                } else {
                    match result {
                        Ok(Ok(Some(result))) => SessionState::Complete(result),
                        Ok(Ok(None)) => SessionState::Cancelled,
                        Ok(Err(error)) => SessionState::Error(error),
                        Err(_) => {
                            SessionState::Error("Recording worker stopped unexpectedly".into())
                        }
                    }
                });
            })?;
        Ok(Self { shared })
    }

    pub fn state(&self) -> SessionState {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn audio(&self) -> Option<Arc<Recording>> {
        self.shared
            .audio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn save_status(&self) -> Option<Result<String, String>> {
        self.shared
            .saved
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .clone()
    }

    pub fn timestamp_ms(&self) -> Option<u64> {
        self.shared
            .saved
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .timestamp_ms
    }

    pub fn is_saving(&self) -> bool {
        self.shared
            .saved
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .busy
    }

    /// save only, preserving the completed analysis and accepted PCM while the worker runs
    pub fn retry_save(&self, history: crate::history::HistoryStore) -> std::io::Result<bool> {
        let SessionState::Complete(result) = self.state() else {
            return Ok(false);
        };
        let mut save = self.shared.saved.lock().unwrap_or_else(|e| e.into_inner());
        // navigation cancels active work, not an explicit save of a retained completed result
        if save.busy || matches!(save.status, Some(Ok(_))) {
            return Ok(false);
        }
        save.busy = true;
        let worker = Arc::clone(&self.shared);
        if let Err(error) = thread::Builder::new()
            .name("pitchee-save".into())
            .spawn(move || save_completed(&worker, &result, history))
        {
            save.busy = false;
            save.status = Some(Err(error.to_string()));
            return Err(error);
        }
        Ok(true)
    }

    pub fn take_peak(&self) -> f32 {
        self.shared
            .meter
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or(0., |meter| meter.take_peak())
    }

    pub fn stop(&self) {
        let _ = self
            .shared
            .command
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire);
    }

    pub fn cancel(&self) {
        self.shared.command.store(2, Ordering::Release);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(crate) trait Input {
    fn meter(&self) -> Option<crate::audio::CaptureMeter> {
        None
    }
    fn status(&self) -> Result<CaptureStatus, AudioError>;
    fn window(&mut self) -> Option<CaptureWindow>;
    fn finish(self) -> Result<(Recording, Vec<CaptureWindow>), AudioError>;
}

impl Input for Capture {
    fn meter(&self) -> Option<crate::audio::CaptureMeter> {
        Some(self.meter())
    }
    fn status(&self) -> Result<CaptureStatus, AudioError> {
        self.status()
    }
    fn window(&mut self) -> Option<CaptureWindow> {
        self.try_window()
    }
    fn finish(self) -> Result<(Recording, Vec<CaptureWindow>), AudioError> {
        self.stop_assessment()
    }
}

trait Inference {
    fn vad(&mut self, recording: &Recording) -> Result<Vec<VadInterval>, String>;
    fn analyze(
        &mut self,
        recording: &Recording,
        profile: ScoreProfile,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<AnalysisResult, String>;
}

impl Inference for Analyzer {
    fn vad(&mut self, recording: &Recording) -> Result<Vec<VadInterval>, String> {
        let pcm = pcm(recording)?;
        self.detect_vad(pcm).map_err(|e| e.to_string())
    }

    fn analyze(
        &mut self,
        recording: &Recording,
        profile: ScoreProfile,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<AnalysisResult, String> {
        let json = self
            .analyze_pcm(pcm(recording)?, profile, Some(progress))
            .map_err(|e| e.to_string())?;
        AnalysisResult::parse(&json).map_err(|e| e.to_string())
    }
}

fn pcm(recording: &Recording) -> Result<Pcm<'_>, String> {
    Pcm::new(
        &recording.samples,
        recording.sample_rate,
        u32::from(recording.channels),
    )
    .map_err(|e| e.to_string())
}

fn add_window(
    analyzer: &mut impl Inference,
    tracker: &mut SpeechIntervalTracker,
    window: CaptureWindow,
) {
    let offset = window.start_frame as f64 / f64::from(window.recording.sample_rate);
    if let Ok(intervals) = analyzer.vad(&window.recording) {
        for interval in intervals {
            tracker.add(
                offset + interval.start_seconds,
                offset + interval.end_seconds,
            );
        }
    }
}

fn run(
    shared: &Shared,
    analyzer: &mut impl Inference,
    mut capture: impl Input,
    profile: ScoreProfile,
) -> Result<Option<AnalysisResult>, String> {
    let mut tracker = SpeechIntervalTracker::default();
    *shared.meter.lock().unwrap_or_else(|e| e.into_inner()) = capture.meter();
    shared.set(SessionState::Recording {
        elapsed: 0.0,
        speech: 0.0,
    });
    loop {
        if shared.cancelled() {
            return Ok(None);
        }
        let status = match capture.status() {
            Ok(status) => Some(status),
            Err(AudioError::Empty) => None,
            Err(error) => return Err(error.to_string()),
        };
        if shared.command.load(Ordering::Acquire) == 1 || status.is_some_and(|s| s.reached_limit) {
            break;
        }
        if let Some(window) = capture.window() {
            add_window(analyzer, &mut tracker, window);
        } else {
            thread::sleep(Duration::from_millis(20));
        }
        shared.set(SessionState::Recording {
            elapsed: status.map_or(0.0, |s| s.duration.as_secs_f64()),
            speech: tracker.total_seconds(),
        });
    }
    shared.set(SessionState::Finalizing);
    let (recording, pending) = capture.finish().map_err(|e| e.to_string())?;
    for window in pending {
        if shared.cancelled() {
            return Ok(None);
        }
        add_window(analyzer, &mut tracker, window);
    }
    if shared.cancelled() {
        return Ok(None);
    }
    let channels = usize::from(recording.channels);
    recording.validate().map_err(|e| e.to_string())?;
    let frames = recording.samples.len() / channels;
    let window_frames = (u64::from(recording.sample_rate) * 900 / 1000) as usize;
    let start_frame = frames.saturating_sub(window_frames);
    let final_window = CaptureWindow {
        start_frame: start_frame as u64,
        recording: Recording {
            samples: recording.samples[start_frame * channels..].to_vec(),
            sample_rate: recording.sample_rate,
            channels: recording.channels,
        },
    };
    add_window(analyzer, &mut tracker, final_window);
    let policy = AssessmentPolicy::new(u64::from(recording.sample_rate))
        .map_err(|_| "Invalid recording clock")?;
    if !policy
        .finish_eligible(frames as u64, tracker.total_seconds())
        .map_err(|_| "Invalid speech duration")?
    {
        return Err("Valid speech must be at least 5 seconds. Please record again.".into());
    }
    if shared.cancelled() {
        return Ok(None);
    }
    shared.set(SessionState::Analyzing(None));
    let recording = Arc::new(recording);
    *shared.audio.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&recording));
    analyzer
        .analyze(&recording, profile, &mut |event| {
            if !shared.cancelled() {
                shared.set(SessionState::Analyzing(Some(event)));
            }
        })
        .map(Some)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{collections::VecDeque, rc::Rc};

    pub(crate) fn completed_fixture() -> Session {
        let session = Session {
            shared: Arc::new(shared()),
        };
        session.shared.set(SessionState::Complete(
            AnalysisResult::parse(include_str!(
                "../tests/fixtures/native-masculinization.json"
            ))
            .unwrap(),
        ));
        *session.shared.audio.lock().unwrap() = Some(Arc::new(recording(6)));
        session.shared.saved.lock().unwrap().timestamp_ms = Some(1234);
        session
    }

    #[test]
    fn published_save_retry_resyncs_same_id_and_never_resurrects_deleted_audio() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = crate::history::HistoryStore::new(directory.path().join("history"));
        let session = completed_fixture();
        let SessionState::Complete(result) = session.state() else {
            panic!()
        };
        let mut published = None;
        let entry = store
            .append_retrying(&result, &session.audio().unwrap(), 1234, &mut published)
            .unwrap();
        assert_eq!(published.as_ref(), Some(&entry.id));
        {
            let mut save = session.shared.saved.lock().unwrap();
            save.status = Some(Err("sync failed after publication".into()));
            save.published = Some((store.clone(), entry.id.clone()));
        }
        // a caller cannot redirect an already-published attempt into a second store
        let other = crate::history::HistoryStore::new(directory.path().join("other"));
        assert!(session.retry_save(other.clone()).unwrap());
        wait_for_save(&session);
        assert_eq!(session.save_status(), Some(Ok(entry.id.clone())));
        assert_eq!(store.list().unwrap().entries.len(), 1);
        assert!(other.list().unwrap().entries.is_empty());
        let mut wrong_audio = recording(6);
        wrong_audio.samples[0] = 0.1;
        assert!(
            store
                .append_retrying(&result, &wrong_audio, 1234, &mut published)
                .is_err()
        );
        store.delete(&entry.id).unwrap();
        assert!(
            store
                .append_retrying(&result, &session.audio().unwrap(), 1234, &mut published)
                .is_err()
        );
        assert!(store.list().unwrap().entries.is_empty());
    }

    #[test]
    fn concurrent_save_actions_publish_once_and_cancelled_work_refuses_retry() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = crate::history::HistoryStore::new(directory.path().join("history"));
        let session = Arc::new(completed_fixture());
        let mut threads = Vec::new();
        for _ in 0..8 {
            let session = Arc::clone(&session);
            let store = store.clone();
            threads.push(thread::spawn(move || session.retry_save(store).unwrap()));
        }
        assert_eq!(
            threads
                .into_iter()
                .map(|thread| thread.join().unwrap())
                .filter(|started| *started)
                .count(),
            1
        );
        wait_for_save(&session);
        assert_eq!(store.list().unwrap().entries.len(), 1);
        let cancelled = completed_fixture();
        cancelled.shared.set(SessionState::Cancelled);
        cancelled.cancel();
        assert!(!cancelled.retry_save(store).unwrap());
    }

    #[test]
    fn navigation_cancel_keeps_retained_completed_result_saveable() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let store = crate::history::HistoryStore::new(directory.path().join("history"));
        let session = completed_fixture();
        session.cancel();
        assert!(session.retry_save(store.clone()).unwrap());
        wait_for_save(&session);
        assert!(matches!(session.state(), SessionState::Complete(_)));
        assert_eq!(store.list().unwrap().entries.len(), 1);
    }

    #[test]
    fn save_only_retry_keeps_result_audio_and_original_timestamp_without_inference() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let path = directory.path().join("blocked");
        std::fs::write(&path, b"untouched").unwrap();
        let store = crate::history::HistoryStore::new(path.clone());
        let result = AnalysisResult::parse(include_str!(
            "../tests/fixtures/native-masculinization.json"
        ))
        .unwrap();
        let audio = Arc::new(recording(6));
        let session = Session {
            shared: Arc::new(shared()),
        };
        session.shared.set(SessionState::Complete(result.clone()));
        *session.shared.audio.lock().unwrap() = Some(audio.clone());
        session.shared.saved.lock().unwrap().timestamp_ms = Some(1234);
        assert!(session.retry_save(store.clone()).unwrap());
        wait_for_save(&session);
        assert!(session.save_status().unwrap().is_err());
        assert!(matches!(session.state(), SessionState::Complete(ref saved) if *saved == result));
        assert!(Arc::ptr_eq(&session.audio().unwrap(), &audio));
        assert_eq!(std::fs::read(&path).unwrap(), b"untouched");
        std::fs::rename(&path, directory.path().join("preserved")).unwrap();
        assert!(session.retry_save(store.clone()).unwrap());
        wait_for_save(&session);
        assert!(session.save_status().unwrap().is_ok());
        assert!(!session.retry_save(store.clone()).unwrap());
        let listing = store.list().unwrap();
        assert_eq!(listing.entries.len(), 1);
        assert_eq!(listing.entries[0].timestamp_ms, 1234);
        assert_eq!(store.load(&listing.entries[0].id).unwrap().result, result);
    }

    fn wait_for_save(session: &Session) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while session.is_saving() {
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
    }

    struct FakeInput {
        recording: Recording,
        windows: Vec<CaptureWindow>,
    }
    impl Input for FakeInput {
        fn status(&self) -> Result<CaptureStatus, AudioError> {
            Ok(CaptureStatus {
                duration: Duration::from_secs(6),
                reached_limit: true,
            })
        }
        fn window(&mut self) -> Option<CaptureWindow> {
            None
        }
        fn finish(self) -> Result<(Recording, Vec<CaptureWindow>), AudioError> {
            Ok((self.recording, self.windows))
        }
    }

    struct FakeAnalyzer {
        fail: bool,
        responses: VecDeque<Result<Vec<VadInterval>, String>>,
        analyzed: bool,
        owner: Rc<thread::ThreadId>,
    }
    impl Inference for FakeAnalyzer {
        fn vad(&mut self, _: &Recording) -> Result<Vec<VadInterval>, String> {
            assert_eq!(*self.owner, thread::current().id());
            self.responses.pop_front().unwrap_or_else(|| Ok(Vec::new()))
        }
        fn analyze(
            &mut self,
            _: &Recording,
            profile: ScoreProfile,
            _: &mut dyn FnMut(Progress),
        ) -> Result<AnalysisResult, String> {
            assert_eq!(*self.owner, thread::current().id());
            assert_eq!(profile, ScoreProfile::Masculinization);
            self.analyzed = true;
            if self.fail {
                return Err("inference failed".into());
            }
            AnalysisResult::parse(include_str!(
                "../tests/fixtures/native-masculinization.json"
            ))
            .map_err(|e| e.to_string())
        }
    }

    fn recording(seconds: usize) -> Recording {
        Recording {
            samples: vec![0.0; seconds * 100],
            sample_rate: 100,
            channels: 1,
        }
    }
    fn shared() -> Shared {
        Shared {
            state: Mutex::new(SessionState::Starting),
            audio: Mutex::new(None),
            saved: Mutex::new(HistorySave::default()),
            meter: Mutex::new(None),
            command: AtomicU8::new(0),
        }
    }
    fn analyzer(responses: Vec<Result<Vec<VadInterval>, String>>) -> FakeAnalyzer {
        FakeAnalyzer {
            fail: false,
            responses: responses.into(),
            analyzed: false,
            owner: Rc::new(thread::current().id()),
        }
    }

    #[test]
    fn final_queue_and_forced_suffix_are_drained_before_eligibility() {
        let windows = (0..5)
            .map(|second| CaptureWindow {
                start_frame: second * 100,
                recording: recording(1),
            })
            .collect();
        let mut responses = vec![
            Ok(vec![VadInterval {
                start_seconds: 0.0,
                end_seconds: 1.0
            }]);
            4
        ];
        responses.push(Err("failed window".into()));
        responses.push(Ok(vec![VadInterval {
            start_seconds: 0.0,
            end_seconds: 0.9,
        }]));
        let mut native = analyzer(responses);
        let result = run(
            &shared(),
            &mut native,
            FakeInput {
                recording: recording(6),
                windows,
            },
            ScoreProfile::Masculinization,
        );
        assert!(result.is_err());
        assert!(!native.analyzed);

        let windows = (0..5)
            .map(|second| CaptureWindow {
                start_frame: second * 100,
                recording: recording(1),
            })
            .collect();
        let mut responses = vec![
            Ok(vec![VadInterval {
                start_seconds: 0.0,
                end_seconds: 1.0
            }]);
            5
        ];
        responses.push(Ok(vec![]));
        let mut native = analyzer(responses);
        assert!(
            run(
                &shared(),
                &mut native,
                FakeInput {
                    recording: recording(6),
                    windows
                },
                ScoreProfile::Masculinization
            )
            .unwrap()
            .is_some()
        );
        assert!(native.analyzed);
        assert!(native.responses.is_empty());
    }

    #[test]
    fn cancellation_drops_capture_without_running_vad_or_inference() {
        let state = shared();
        state.command.store(2, Ordering::Release);
        let mut native = analyzer(vec![]);
        assert!(
            run(
                &state,
                &mut native,
                FakeInput {
                    recording: recording(6),
                    windows: vec![]
                },
                ScoreProfile::Masculinization
            )
            .unwrap()
            .is_none()
        );
        assert!(!native.analyzed);
    }

    #[test]
    fn eligible_audio_is_retained_and_can_be_reanalyzed_without_input() {
        let state = shared();
        let windows = (0..5)
            .map(|second| CaptureWindow {
                start_frame: second * 100,
                recording: recording(1),
            })
            .collect();
        let mut native = analyzer(vec![
            Ok(vec![VadInterval {
                start_seconds: 0.,
                end_seconds: 1.
            }]);
            5
        ]);
        native.fail = true;
        let result = run(
            &state,
            &mut native,
            FakeInput {
                recording: recording(6),
                windows,
            },
            ScoreProfile::Masculinization,
        );
        assert!(result.is_err());
        let audio = state.audio.lock().unwrap().clone().unwrap();
        assert_eq!(audio.samples.len(), 600);
        let expected = Arc::clone(&audio);
        let retry = Session::job(
            || Ok(analyzer(vec![])),
            Some(audio),
            move |shared, native| {
                let audio = shared.audio.lock().unwrap().clone().unwrap();
                assert!(Arc::ptr_eq(&audio, &expected));
                native
                    .analyze(&audio, ScoreProfile::Masculinization, &mut |_| {})
                    .map(Some)
            },
        )
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !retry.state().is_finished() {
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
        assert!(matches!(retry.state(), SessionState::Complete(_)));
        assert_eq!(retry.audio().unwrap().samples.len(), 600);
    }

    #[test]
    fn forced_final_speech_can_unlock_analysis() {
        let windows = (0..5)
            .map(|second| CaptureWindow {
                start_frame: second * 100,
                recording: recording(1),
            })
            .collect();
        let mut responses = vec![
            Ok(vec![VadInterval {
                start_seconds: 0.0,
                end_seconds: 1.0
            }]);
            4
        ];
        responses.push(Ok(vec![VadInterval {
            start_seconds: 0.0,
            end_seconds: 0.2,
        }]));
        responses.push(Ok(vec![VadInterval {
            start_seconds: 0.0,
            end_seconds: 0.9,
        }]));
        let mut native = analyzer(responses);
        assert!(
            run(
                &shared(),
                &mut native,
                FakeInput {
                    recording: recording(6),
                    windows
                },
                ScoreProfile::Masculinization
            )
            .unwrap()
            .is_some()
        );
        assert!(native.analyzed);
    }

    #[test]
    fn initialization_failure_never_opens_input() {
        let opened = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let input_opened = Arc::clone(&opened);
        let session = Session::spawn(
            || Err::<FakeAnalyzer, _>("missing models".into()),
            move || {
                input_opened.store(true, Ordering::Release);
                Ok(FakeInput {
                    recording: recording(6),
                    windows: vec![],
                })
            },
            ScoreProfile::Masculinization,
        )
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !session.state().is_finished() {
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
        assert!(
            matches!(session.state(), SessionState::Error(ref message) if message == "missing models")
        );
        assert!(!opened.load(Ordering::Acquire));
    }

    #[test]
    fn factories_create_non_send_native_state_on_its_owner_thread() {
        let frontend = thread::current().id();
        let session = Session::spawn(
            move || {
                assert_ne!(thread::current().id(), frontend);
                Ok(analyzer(vec![]))
            },
            || {
                Ok(FakeInput {
                    recording: recording(6),
                    windows: vec![],
                })
            },
            ScoreProfile::Masculinization,
        )
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !session.state().is_finished() {
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
        assert!(matches!(session.state(), SessionState::Error(_)));
    }

    #[test]
    fn history_save_success_and_failure_preserve_the_successful_analysis() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::Builder::new()
            .prefix("pitchee-session-history-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp/opencode")
            .unwrap();
        let valid = crate::history::HistoryStore::new(directory.path().join("history"));
        std::fs::write(directory.path().join("blocked"), b"untouched").unwrap();
        for (store, succeeds) in [
            (valid.clone(), true),
            (
                crate::history::HistoryStore::new(directory.path().join("blocked")),
                false,
            ),
        ] {
            let session = Session::job_with_history(
                || Ok(analyzer(vec![])),
                Some(Arc::new(recording(6))),
                Some(store),
                |shared, native| {
                    let audio = shared.audio.lock().unwrap().clone().unwrap();
                    native
                        .analyze(&audio, ScoreProfile::Masculinization, &mut |_| {})
                        .map(Some)
                },
            )
            .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while !session.state().is_finished() {
                assert!(std::time::Instant::now() < deadline);
                thread::yield_now();
            }
            assert!(matches!(session.state(), SessionState::Complete(_)));
            assert_eq!(session.save_status().unwrap().is_ok(), succeeds);
            assert!(session.audio().is_some());
        }
        assert_eq!(valid.list().unwrap().entries.len(), 1);
        assert_eq!(
            std::fs::read(directory.path().join("blocked")).unwrap(),
            b"untouched"
        );
    }
}
