//! one outstanding request, including an unread completion, per frontend
use crate::{
    core::{Analyzer, CoreError},
    result::{AnalysisResult, ResultError},
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    thread::{self, JoinHandle},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestId(u64);

#[derive(Debug)]
pub struct Completion {
    pub id: RequestId,
    pub path: PathBuf,
    pub result: Result<AnalysisResult, AnalysisError>,
}

#[derive(Debug)]
pub enum AnalysisError {
    Initialization(CoreError),
    Inference(CoreError),
    Decode(ResultError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerError {
    Busy,
    Shutdown,
    Disconnected,
    IdExhausted,
}

/// owns the channel endpoints together so dropping results also closes requests
///
/// dropping this handle detaches the thread without waiting for native calls
pub struct AnalysisWorker {
    requests: Option<SyncSender<Request>>,
    completions: Receiver<Completion>,
    thread: JoinHandle<()>,
    busy: bool,
    disconnected: bool,
    next_id: Option<u64>,
}

struct Request {
    id: RequestId,
    path: PathBuf,
}

trait Analyze {
    fn analyze(&mut self, path: &Path) -> Result<String, CoreError>;
}

impl Analyze for Analyzer {
    fn analyze(&mut self, path: &Path) -> Result<String, CoreError> {
        self.analyze_wav(path)
    }
}

impl AnalysisWorker {
    /// starts a thread without waiting for models, which load on its first request
    pub fn start(models: PathBuf) -> io::Result<Self> {
        Self::spawn(move || Analyzer::new(&models))
    }

    /// accepts one owned path, with ids increasing within this worker's lifetime
    ///
    /// busy includes a completed request whose completion has not been consumed
    pub fn submit(&mut self, path: PathBuf) -> Result<RequestId, WorkerError> {
        let requests = self.requests.as_ref().ok_or(WorkerError::Shutdown)?;
        if self.disconnected || self.thread.is_finished() {
            self.disconnected = true;
            self.busy = false;
            return Err(WorkerError::Disconnected);
        }
        if self.busy {
            return Err(WorkerError::Busy);
        }
        let number = self.next_id.ok_or(WorkerError::IdExhausted)?;
        let id = RequestId(number);
        match requests.try_send(Request { id, path }) {
            Ok(()) => {
                self.busy = true;
                self.next_id = number.checked_add(1);
                Ok(id)
            }
            Err(TrySendError::Full(_)) => Err(WorkerError::Busy),
            Err(TrySendError::Disconnected(_)) => {
                self.disconnected = true;
                Err(WorkerError::Disconnected)
            }
        }
    }

    /// consumes at most one completion without waiting, releasing its busy slot
    ///
    /// shutdown is returned only after accepted work has completed and been consumed
    /// a lost outstanding request is reported as disconnected, including after shutdown
    pub fn try_recv(&mut self) -> Result<Option<Completion>, WorkerError> {
        match self.completions.try_recv() {
            Ok(completion) => {
                self.busy = false;
                Ok(Some(completion))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                if self.busy || self.requests.is_some() {
                    self.disconnected = true;
                }
                self.busy = false;
                Err(if self.disconnected {
                    WorkerError::Disconnected
                } else {
                    WorkerError::Shutdown
                })
            }
        }
    }

    /// closes submissions immediately, allowing already accepted work to finish
    pub fn shutdown(&mut self) {
        self.requests.take();
    }

    fn spawn<F, A>(mut factory: F) -> io::Result<Self>
    where
        F: FnMut() -> Result<A, CoreError> + Send + 'static,
        A: Analyze + 'static,
    {
        let (requests, incoming) = mpsc::sync_channel::<Request>(1);
        let (outgoing, completions) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("pitchee-analysis".into())
            .spawn(move || {
                // only the factory crosses threads, its thread-confined output stays here
                let mut analyzer = None;
                while let Ok(request) = incoming.recv() {
                    let result = (|| {
                        if analyzer.is_none() {
                            // one initialization attempt per request, no automatic retry loop
                            analyzer = Some(factory().map_err(AnalysisError::Initialization)?);
                        }
                        let json = analyzer
                            .as_mut()
                            .unwrap()
                            .analyze(&request.path)
                            .map_err(AnalysisError::Inference)?;
                        AnalysisResult::parse(&json).map_err(AnalysisError::Decode)
                    })();
                    // the one-outstanding invariant leaves room for exactly this completion
                    if outgoing
                        .send(Completion {
                            id: request.id,
                            path: request.path,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            requests: Some(requests),
            completions,
            thread,
            busy: false,
            disconnected: false,
            next_id: Some(1),
        })
    }

    #[cfg(test)]
    fn with_factory<F, A>(factory: F) -> io::Result<Self>
    where
        F: FnMut() -> Result<A, CoreError> + Send + 'static,
        A: Analyze + 'static,
    {
        Self::spawn(factory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        rc::Rc,
        sync::mpsc::{self, Receiver, Sender},
        thread::{self, ThreadId},
        time::{Duration, Instant},
    };

    const TIMEOUT: Duration = Duration::from_secs(5);
    const JSON: &str = include_str!("../tests/fixtures/result.json");

    type TestAction = Box<dyn FnMut(&Path) -> Result<String, CoreError>>;

    struct TestAnalyzer {
        owner: Rc<ThreadId>,
        events: Sender<(&'static str, ThreadId)>,
        action: TestAction,
    }

    impl Analyze for TestAnalyzer {
        fn analyze(&mut self, path: &Path) -> Result<String, CoreError> {
            assert_eq!(*self.owner, thread::current().id());
            self.events.send(("call", thread::current().id())).unwrap();
            (self.action)(path)
        }
    }

    impl Drop for TestAnalyzer {
        fn drop(&mut self) {
            assert_eq!(*self.owner, thread::current().id());
            let _ = self.events.send(("drop", thread::current().id()));
        }
    }

    fn analyzer(
        events: Sender<(&'static str, ThreadId)>,
        action: impl FnMut(&Path) -> Result<String, CoreError> + 'static,
    ) -> TestAnalyzer {
        events.send(("create", thread::current().id())).unwrap();
        TestAnalyzer {
            owner: Rc::new(thread::current().id()),
            events,
            action: Box::new(action),
        }
    }

    fn simple_worker() -> (AnalysisWorker, Receiver<(&'static str, ThreadId)>) {
        let (events, rx) = mpsc::channel();
        let worker =
            AnalysisWorker::with_factory(move || Ok(analyzer(events.clone(), |_| Ok(JSON.into()))))
                .unwrap();
        (worker, rx)
    }

    fn completion(worker: &mut AnalysisWorker) -> Completion {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(result) = worker.try_recv().unwrap() {
                return result;
            }
            assert!(Instant::now() < deadline, "completion timed out");
            thread::yield_now();
        }
    }

    #[test]
    fn decoded_completions_preserve_path_and_increasing_ids_and_reuse_one_thread() {
        let frontend = thread::current().id();
        let (mut worker, events) = simple_worker();
        let first = worker.submit("first.wav".into()).unwrap();
        let done = completion(&mut worker);
        assert_eq!(done.id, first);
        assert_eq!(done.path, PathBuf::from("first.wav"));
        assert_eq!(done.result.unwrap().composite, 75.0);
        let second = worker.submit("second.wav".into()).unwrap();
        assert!(second > first);
        let done = completion(&mut worker);
        assert_eq!(done.id, second);
        assert_eq!(done.path, PathBuf::from("second.wav"));
        assert!(done.result.is_ok());
        worker.shutdown();
        let lifecycle: Vec<_> = (0..4)
            .map(|_| events.recv_timeout(TIMEOUT).unwrap())
            .collect();
        assert_eq!(
            lifecycle.iter().map(|event| event.0).collect::<Vec<_>>(),
            ["create", "call", "call", "drop"]
        );
        let owner = lifecycle[0].1;
        assert_ne!(owner, frontend);
        assert!(lifecycle.iter().all(|event| event.1 == owner));
    }

    #[test]
    fn loading_and_inference_are_nonblocking_and_busy_until_consumed() {
        let (loading, loaded) = mpsc::channel();
        let (load_release, load_gate) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let (call_release, call_gate) = mpsc::channel();
        let mut gates = Some((load_gate, call_gate));
        let mut worker = AnalysisWorker::with_factory(move || {
            loading.send(()).unwrap();
            let (load_gate, call_gate) = gates.take().unwrap();
            load_gate.recv_timeout(TIMEOUT).unwrap();
            Ok(analyzer(events.clone(), move |path| {
                assert_eq!(path, Path::new("one.wav"));
                call_gate.recv_timeout(TIMEOUT).unwrap();
                Ok(JSON.into())
            }))
        })
        .unwrap();
        let id = worker.submit("one.wav".into()).unwrap();
        loaded.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(worker.submit("two.wav".into()), Err(WorkerError::Busy));
        assert!(worker.try_recv().unwrap().is_none());
        load_release.send(()).unwrap();
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "create");
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "call");
        assert_eq!(worker.submit("two.wav".into()), Err(WorkerError::Busy));
        call_release.send(()).unwrap();
        // the worker cannot accept a second request before the first completion is consumed
        assert_eq!(worker.submit("two.wav".into()), Err(WorkerError::Busy));
        assert_eq!(completion(&mut worker).id, id);
        worker.shutdown();
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "drop");
    }

    #[test]
    fn init_inference_and_decode_errors_are_correlated_and_allow_recovery() {
        let (events, _rx) = mpsc::channel();
        let mut attempts = 0;
        let mut worker = AnalysisWorker::with_factory(move || {
            attempts += 1;
            if attempts == 1 {
                return Err(CoreError::UnexpectedNull("test initialization"));
            }
            let mut calls = 0;
            Ok(analyzer(events.clone(), move |_| {
                calls += 1;
                match calls {
                    1 => Err(CoreError::UnexpectedNull("test inference")),
                    2 => Ok("{}".into()),
                    _ => Ok(JSON.into()),
                }
            }))
        })
        .unwrap();
        let mut previous = None;
        for stage in 0..4 {
            let path = PathBuf::from(format!("{stage}.wav"));
            let id = worker.submit(path.clone()).unwrap();
            assert!(previous.is_none_or(|old| id > old));
            previous = Some(id);
            let done = completion(&mut worker);
            assert_eq!((done.id, done.path), (id, path));
            match stage {
                0 => assert!(matches!(done.result, Err(AnalysisError::Initialization(_)))),
                1 => assert!(matches!(done.result, Err(AnalysisError::Inference(_)))),
                2 => assert!(matches!(done.result, Err(AnalysisError::Decode(_)))),
                _ => assert!(done.result.is_ok()),
            }
        }
    }

    #[test]
    fn shutdown_preserves_accepted_work_and_closes_submissions() {
        let (events, rx) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let mut gate = Some(gate);
        let mut worker = AnalysisWorker::with_factory(move || {
            let gate = gate.take().unwrap();
            Ok(analyzer(events.clone(), move |_| {
                gate.recv_timeout(TIMEOUT).unwrap();
                Ok(JSON.into())
            }))
        })
        .unwrap();
        let id = worker.submit("queued.wav".into()).unwrap();
        worker.shutdown();
        worker.shutdown();
        assert_eq!(
            worker.submit("rejected.wav".into()),
            Err(WorkerError::Shutdown)
        );
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "create");
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "call");
        assert!(worker.try_recv().unwrap().is_none());
        release.send(()).unwrap();
        assert_eq!(completion(&mut worker).id, id);
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "drop");
    }

    #[test]
    fn dropping_during_inference_detaches_and_destroys_on_worker() {
        let (events, rx) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let mut gate = Some(gate);
        let mut worker = AnalysisWorker::with_factory(move || {
            let gate = gate.take().unwrap();
            Ok(analyzer(events.clone(), move |_| {
                gate.recv_timeout(TIMEOUT).unwrap();
                Ok(JSON.into())
            }))
        })
        .unwrap();
        worker.submit("blocked.wav".into()).unwrap();
        let owner = rx.recv_timeout(TIMEOUT).unwrap().1;
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap().0, "call");
        let (dropped, drop_rx) = mpsc::channel();
        thread::spawn(move || {
            drop(worker);
            dropped.send(()).unwrap();
        });
        drop_rx.recv_timeout(TIMEOUT).unwrap();
        release.send(()).unwrap();
        assert_eq!(rx.recv_timeout(TIMEOUT).unwrap(), ("drop", owner));
        assert_ne!(owner, thread::current().id());
    }

    #[test]
    fn dropping_idle_frontend_wakes_worker_after_completion() {
        let (mut worker, events) = simple_worker();
        worker.submit("one.wav".into()).unwrap();
        completion(&mut worker);
        assert_eq!(events.recv_timeout(TIMEOUT).unwrap().0, "create");
        let owner = events.recv_timeout(TIMEOUT).unwrap().1;
        drop(worker);
        assert_eq!(events.recv_timeout(TIMEOUT).unwrap(), ("drop", owner));
    }

    #[test]
    fn panics_disconnect_without_an_invented_completion_or_permanent_busy() {
        for during_init in [true, false] {
            let (events, _rx) = mpsc::channel();
            let mut worker = AnalysisWorker::with_factory(move || {
                assert!(!during_init, "test initialization panic");
                Ok(analyzer(events.clone(), |_| panic!("test inference panic")))
            })
            .unwrap();
            worker.submit("panic.wav".into()).unwrap();
            let deadline = Instant::now() + TIMEOUT;
            loop {
                match worker.try_recv() {
                    Err(WorkerError::Disconnected) => break,
                    Ok(None) => {}
                    other => panic!("unexpected receive: {other:?}"),
                }
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }
            assert_eq!(
                worker.submit("later.wav".into()),
                Err(WorkerError::Disconnected)
            );
        }
    }

    #[test]
    fn configured_native_worker_reports_invalid_model_path() {
        if std::env::var_os("PITCHEE_CORE_LIBRARY").is_none() {
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let mut worker = AnalysisWorker::start(directory.path().join("missing-models")).unwrap();
        let path = directory.path().join("missing.wav");
        let id = worker.submit(path.clone()).unwrap();
        let done = completion(&mut worker);
        assert_eq!((done.id, done.path), (id, path));
        assert!(matches!(done.result, Err(AnalysisError::Initialization(_))));
    }
}
