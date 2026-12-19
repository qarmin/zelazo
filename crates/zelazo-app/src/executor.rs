use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};

use web_time::Instant;

use crate::task::Job;

/// A job that panicked; the panic is caught so one bad task cannot take the application down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskPanic {
    pub message: String,
}

pub type Completed<Msg> = Result<Msg, TaskPanic>;

/// Where tasks run. The application only ever sees finished results through `poll`, in the order the executor returns them.
pub trait Executor<Msg> {
    fn spawn(&mut self, job: Job<Msg>);
    fn poll(&mut self) -> Vec<Completed<Msg>>;
    fn pending(&self) -> usize;
    /// Waits until every spawned job has finished (their results may still need `poll`); false when the timeout ran out first.
    fn wait_idle(&mut self, timeout: Duration) -> bool;
}

fn run_caught<Msg>(job: Job<Msg>) -> Completed<Msg> {
    catch_unwind(AssertUnwindSafe(job)).map_err(|payload| TaskPanic {
        message: panic_message(payload.as_ref()),
    })
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a task panicked without a message".to_owned())
}

/// Runs jobs on the caller's thread when `poll` is called, in the order they were spawned: tests and replays are deterministic.
pub struct InlineExecutor<Msg> {
    queue: VecDeque<Job<Msg>>,
    waker: Option<Waker>,
}

impl<Msg> Default for InlineExecutor<Msg> {
    fn default() -> Self {
        Self {
            queue: VecDeque::new(),
            waker: None,
        }
    }
}

impl<Msg> InlineExecutor<Msg> {
    pub fn new() -> Self {
        Self::default()
    }

    /// An executor that calls `waker` for every spawned job, so a window loop without threads (the browser) comes back
    /// to `poll` and runs it.
    pub fn with_waker(waker: Waker) -> Self {
        Self {
            queue: VecDeque::new(),
            waker: Some(waker),
        }
    }
}

impl<Msg> Executor<Msg> for InlineExecutor<Msg> {
    fn spawn(&mut self, job: Job<Msg>) {
        self.queue.push_back(job);
        if let Some(wake) = &self.waker {
            wake();
        }
    }

    fn poll(&mut self) -> Vec<Completed<Msg>> {
        std::mem::take(&mut self.queue).into_iter().map(run_caught).collect()
    }

    fn pending(&self) -> usize {
        self.queue.len()
    }

    fn wait_idle(&mut self, _timeout: Duration) -> bool {
        true
    }
}

pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// A fixed pool of worker threads built on std only, no async runtime. The optional waker is called after each result
/// so a window event loop can wake up and `poll`.
pub struct ThreadPool<Msg: Send + 'static> {
    jobs: Option<mpsc::Sender<Job<Msg>>>,
    results: mpsc::Receiver<Completed<Msg>>,
    in_flight: Arc<AtomicUsize>,
    workers: Vec<JoinHandle<()>>,
}

impl<Msg: Send + 'static> ThreadPool<Msg> {
    pub fn new(threads: usize, waker: Option<&Waker>) -> Self {
        let (job_sender, job_receiver) = mpsc::channel::<Job<Msg>>();
        let (result_sender, results) = mpsc::channel::<Completed<Msg>>();
        let job_receiver = Arc::new(Mutex::new(job_receiver));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let workers = (0..threads.max(1))
            .map(|_| {
                let (jobs, results, in_flight, waker) = (
                    Arc::clone(&job_receiver),
                    result_sender.clone(),
                    Arc::clone(&in_flight),
                    waker.cloned(),
                );
                std::thread::Builder::new()
                    .name("zelazo-task".to_owned())
                    .spawn(move || worker(&jobs, &results, &in_flight, waker.as_ref()))
            })
            .filter_map(Result::ok)
            .collect();
        Self {
            jobs: Some(job_sender),
            results,
            in_flight,
            workers,
        }
    }

    pub fn with_default_threads(waker: Option<&Waker>) -> Self {
        let threads = std::thread::available_parallelism().map_or(2, usize::from).clamp(2, 8);
        Self::new(threads, waker)
    }
}

fn worker<Msg>(
    jobs: &Mutex<mpsc::Receiver<Job<Msg>>>,
    results: &mpsc::Sender<Completed<Msg>>,
    in_flight: &AtomicUsize,
    waker: Option<&Waker>,
) {
    loop {
        let next = jobs.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok(job) = next else { return };
        let outcome = run_caught(job);
        let delivered = results.send(outcome).is_ok();
        in_flight.fetch_sub(1, Ordering::SeqCst);
        if delivered && let Some(wake) = waker {
            wake();
        }
    }
}

impl<Msg: Send + 'static> Executor<Msg> for ThreadPool<Msg> {
    fn spawn(&mut self, job: Job<Msg>) {
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        let sent = self.jobs.as_ref().is_some_and(|sender| sender.send(job).is_ok());
        if !sent {
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn poll(&mut self) -> Vec<Completed<Msg>> {
        self.results.try_iter().collect()
    }

    fn pending(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }

    fn wait_idle(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while self.pending() > 0 {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }
}

impl<Msg: Send + 'static> Drop for ThreadPool<Msg> {
    fn drop(&mut self) {
        self.jobs = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job<Msg: Send + 'static>(work: impl FnOnce() -> Msg + Send + 'static) -> Job<Msg> {
        Box::new(work)
    }

    #[test]
    fn inline_with_a_waker_wakes_for_every_spawned_job_and_still_runs_them_on_poll() {
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        let mut executor = InlineExecutor::with_waker(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        executor.spawn(job(|| 1));
        executor.spawn(job(|| 2));
        assert_eq!(woken.load(Ordering::SeqCst), 2);
        assert_eq!(executor.poll(), vec![Ok(1), Ok(2)]);
    }

    #[test]
    fn inline_runs_nothing_until_polled_then_in_spawn_order() {
        let mut executor = InlineExecutor::new();
        executor.spawn(job(|| 1));
        executor.spawn(job(|| 2));
        assert_eq!(executor.pending(), 2);
        assert_eq!(executor.poll(), vec![Ok(1), Ok(2)]);
        assert_eq!(executor.pending(), 0);
        assert!(executor.poll().is_empty());
    }

    #[test]
    fn a_panicking_job_becomes_a_typed_failure_and_the_next_job_still_runs() {
        let mut executor = InlineExecutor::new();
        executor.spawn(job(|| -> u8 { panic!("boom {}", 7) }));
        executor.spawn(job(|| 5u8));
        let outcome = executor.poll();
        assert_eq!(
            outcome,
            vec![
                Err(TaskPanic {
                    message: "boom 7".into()
                }),
                Ok(5)
            ]
        );
    }

    #[test]
    fn the_pool_runs_jobs_in_parallel_threads_and_reports_every_result() {
        let mut pool = ThreadPool::new(4, None);
        for number in 0..50 {
            pool.spawn(job(move || number * 2));
        }
        assert!(pool.wait_idle(Duration::from_secs(10)));
        let mut results: Vec<i32> = pool.poll().into_iter().map(|r| r.expect("no panics")).collect();
        results.sort_unstable();
        assert_eq!(results, (0..50).map(|n| n * 2).collect::<Vec<_>>());
        assert_eq!(pool.pending(), 0);
    }

    #[test]
    fn the_pool_survives_a_panic_and_wakes_the_listener_for_each_result() {
        let woken = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&woken);
        let waker: Waker = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let mut pool = ThreadPool::new(2, Some(&waker));
        pool.spawn(job(|| -> u8 { panic!("bad") }));
        pool.spawn(job(|| 9u8));
        assert!(pool.wait_idle(Duration::from_secs(10)));
        std::thread::sleep(Duration::from_millis(20));
        let outcome = pool.poll();
        assert_eq!(outcome.iter().filter(|r| r.is_err()).count(), 1);
        assert!(outcome.contains(&Ok(9)));
        assert_eq!(woken.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn wait_idle_times_out_on_slow_jobs() {
        let mut pool = ThreadPool::new(1, None);
        pool.spawn(job(|| {
            std::thread::sleep(Duration::from_millis(300));
            1
        }));
        assert!(!pool.wait_idle(Duration::from_millis(20)));
        assert!(pool.wait_idle(Duration::from_secs(10)));
    }
}
