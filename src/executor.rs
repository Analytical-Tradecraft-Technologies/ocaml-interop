// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

//! Runs OCaml code for threads that must not enter the OCaml runtime.
//!
//! Some threads should never take the OCaml runtime lock. An async runtime's
//! worker threads are the usual example: blocking one of them on the lock
//! stalls every task scheduled on it, and registering short-lived threads
//! with OCaml is costly and easy to get wrong. [`OCamlExecutor`] gives those
//! threads a way to have OCaml code run for them anyway:
//!
//! 1. [`OCamlExecutor::create`] returns a submitting handle and an
//!    [`OCamlExecutorWorker`].
//! 2. A thread that already belongs to OCaml (for example one started with
//!    `Thread.create` and calling into Rust through an exported function)
//!    calls [`OCamlExecutorWorker::run`]. It waits for jobs with the runtime
//!    lock released, then runs each job while holding the lock.
//! 3. Any thread submits a closure with [`OCamlExecutor::submit`] and gets an
//!    [`OCamlJob`]. The job can be awaited as a [`Future`] from async code, or
//!    waited for with [`OCamlJob::wait`] from a plain thread.
//!
//! Only `Send` Rust values cross between threads. OCaml values never leave
//! the worker thread: a job converts its inputs to OCaml and its result back
//! to Rust before it returns.

use std::{
    any::Any,
    fmt,
    future::Future,
    mem,
    panic::{catch_unwind, AssertUnwindSafe},
    pin::Pin,
    sync::{mpsc, Arc, Condvar, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, Waker},
};

use crate::OCamlRuntime;

/// A submitted job, type-erased so one queue can carry any result type.
type Job = Box<dyn FnOnce(&mut OCamlRuntime) + Send>;

/// Submits jobs to run on an OCaml thread.
///
/// Cloning the handle shares the same queue. The worker stops once every
/// handle has been dropped and the queued jobs have run.
#[derive(Clone)]
pub struct OCamlExecutor {
    jobs: mpsc::Sender<Job>,
}

/// Runs jobs submitted through an [`OCamlExecutor`], on the thread that calls
/// [`run`](OCamlExecutorWorker::run).
pub struct OCamlExecutorWorker {
    jobs: mpsc::Receiver<Job>,
}

impl OCamlExecutor {
    /// Creates a submitting handle and the worker that runs its jobs.
    ///
    /// Jobs run one at a time, in the order they were submitted.
    pub fn create() -> (OCamlExecutor, OCamlExecutorWorker) {
        let (sender, receiver) = mpsc::channel();
        (
            OCamlExecutor { jobs: sender },
            OCamlExecutorWorker { jobs: receiver },
        )
    }

    /// Queues `job` to run on the worker thread with the runtime lock held.
    ///
    /// This never blocks and never touches the OCaml runtime, so it is safe
    /// to call from any thread, including async runtime workers. The queue is
    /// unbounded.
    ///
    /// The returned [`OCamlJob`] resolves to the job's result. Dropping it
    /// does not cancel the job, which still runs. A panic in the job, including
    /// one caused by an OCaml exception from a function called through
    /// [`ocaml!`](crate::ocaml), is caught on the worker thread and reported as
    /// [`OCamlJobError::Panicked`].
    pub fn submit<F, R>(&self, job: F) -> OCamlJob<R>
    where
        F: FnOnce(&mut OCamlRuntime) -> R + Send + 'static,
        R: Send + 'static,
    {
        let slot = Arc::new(Slot::new());
        let completer = Completer {
            slot: Some(Arc::clone(&slot)),
        };
        let job: Job = Box::new(move |cr: &mut OCamlRuntime| {
            let outcome = catch_unwind(AssertUnwindSafe(|| job(cr)))
                .map_err(|payload| OCamlJobError::Panicked(panic_message(payload)));
            completer.complete(outcome);
        });
        // If the worker is gone, `send` hands the job back inside the error,
        // and dropping it here completes the slot with `Closed`.
        let _ = self.jobs.send(job);
        OCamlJob { slot }
    }
}

impl OCamlExecutorWorker {
    /// Runs submitted jobs on the calling thread until every
    /// [`OCamlExecutor`] handle has been dropped and the queue is empty.
    ///
    /// The runtime lock is released while waiting for the next job, so other
    /// OCaml threads keep running, and pending OCaml signal handlers are not
    /// run at that point (see [`OCamlRuntime::releasing_runtime`]). Each job
    /// runs with the lock held, on this thread.
    ///
    /// A job must not wait for another job on the same executor, because the
    /// worker runs one job at a time and the wait would never end.
    pub fn run(self, cr: &mut OCamlRuntime) {
        while let Ok(job) = cr.releasing_runtime(|| self.jobs.recv()) {
            job(cr);
        }
    }
}

/// Why an [`OCamlJob`] produced no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OCamlJobError {
    /// The worker stopped, or was dropped, before the job ran.
    Closed,
    /// The job panicked. The string is the panic message, when it had one.
    Panicked(String),
}

impl fmt::Display for OCamlJobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OCamlJobError::Closed => f.write_str("the OCaml executor stopped before the job ran"),
            OCamlJobError::Panicked(message) => write!(f, "the OCaml job panicked: {message}"),
        }
    }
}

impl std::error::Error for OCamlJobError {}

/// The pending result of a job submitted with [`OCamlExecutor::submit`].
///
/// Await it from async code, or call [`wait`](OCamlJob::wait) from a plain
/// thread. Either way it yields the result exactly once.
pub struct OCamlJob<R> {
    slot: Arc<Slot<R>>,
}

impl<R> OCamlJob<R> {
    /// Blocks the calling thread until the job has finished.
    ///
    /// Do not call this from a thread that holds the OCaml runtime lock: the
    /// worker needs the lock to run the job, so the wait could never end. In
    /// an exported function, wait inside
    /// [`OCamlRuntime::releasing_runtime`].
    pub fn wait(self) -> Result<R, OCamlJobError> {
        let mut state = self.slot.lock();
        loop {
            match mem::replace(&mut *state, State::Taken) {
                State::Ready(outcome) => return outcome,
                pending @ State::Pending(_) => {
                    *state = pending;
                    state = self
                        .slot
                        .ready
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                State::Taken => unreachable!("an OCamlJob result is only taken once"),
            }
        }
    }
}

impl<R> Future for OCamlJob<R> {
    type Output = Result<R, OCamlJobError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.slot.lock();
        match mem::replace(&mut *state, State::Taken) {
            State::Ready(outcome) => Poll::Ready(outcome),
            State::Pending(_) => {
                *state = State::Pending(Some(cx.waker().clone()));
                Poll::Pending
            }
            State::Taken => panic!("OCamlJob polled after it completed"),
        }
    }
}

/// Where a job's outcome is stored until its [`OCamlJob`] takes it.
struct Slot<R> {
    state: Mutex<State<R>>,
    ready: Condvar,
}

enum State<R> {
    /// The job has not finished. Holds the waker of the latest poll, if any.
    Pending(Option<Waker>),
    /// The job finished; the outcome has not been taken yet.
    Ready(Result<R, OCamlJobError>),
    /// The outcome was handed to the caller.
    Taken,
}

impl<R> Slot<R> {
    fn new() -> Self {
        Slot {
            state: Mutex::new(State::Pending(None)),
            ready: Condvar::new(),
        }
    }

    /// Locks the state. Nothing panics while holding the lock, but a poisoned
    /// lock is still usable because every update is a single assignment.
    fn lock(&self) -> MutexGuard<'_, State<R>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stores the outcome and wakes whoever is waiting for it.
    fn complete(&self, outcome: Result<R, OCamlJobError>) {
        let waker = match mem::replace(&mut *self.lock(), State::Ready(outcome)) {
            State::Pending(waker) => waker,
            State::Ready(_) | State::Taken => {
                unreachable!("an OCamlJob outcome is only stored once")
            }
        };
        self.ready.notify_all();
        // Wake outside the lock: the waker may poll the job straight away.
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Completes a slot exactly once: with the job's outcome when the job runs,
/// or with [`OCamlJobError::Closed`] when the job is dropped without running.
struct Completer<R> {
    slot: Option<Arc<Slot<R>>>,
}

impl<R> Completer<R> {
    fn complete(mut self, outcome: Result<R, OCamlJobError>) {
        if let Some(slot) = self.slot.take() {
            slot.complete(outcome);
        }
    }
}

impl<R> Drop for Completer<R> {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.complete(Err(OCamlJobError::Closed));
        }
    }
}

/// Extracts the message from a panic payload, as `std` does when printing one.
fn panic_message(payload: Box<dyn Any + Send>) -> String {
    match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => match payload.downcast::<&'static str>() {
            Ok(message) => (*message).to_owned(),
            Err(_) => String::from("panic payload is not a string"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        task::Wake,
    };

    /// Counts wake-ups so a test can check that a waker was used.
    struct CountingWaker(AtomicUsize);

    impl Wake for CountingWaker {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn submitting_after_the_worker_is_dropped_reports_closed() {
        let (executor, worker) = OCamlExecutor::create();
        drop(worker);
        let job = executor.submit(|_| 1);
        assert_eq!(job.wait(), Err(OCamlJobError::Closed));
    }

    #[test]
    fn queued_jobs_report_closed_when_the_worker_is_dropped() {
        let (executor, worker) = OCamlExecutor::create();
        let first = executor.submit(|_| 1);
        let second = executor.submit(|_| 2);
        drop(worker);
        assert_eq!(first.wait(), Err(OCamlJobError::Closed));
        assert_eq!(second.wait(), Err(OCamlJobError::Closed));
    }

    #[test]
    fn a_polled_job_is_woken_when_it_is_closed() {
        let (executor, worker) = OCamlExecutor::create();
        let mut job = executor.submit(|_| 1);
        let wakes = Arc::new(CountingWaker(AtomicUsize::new(0)));
        let waker = Waker::from(Arc::clone(&wakes));
        let mut cx = Context::from_waker(&waker);

        assert!(Pin::new(&mut job).poll(&mut cx).is_pending());
        drop(worker);
        assert_eq!(wakes.0.load(Ordering::SeqCst), 1);
        assert_eq!(
            Pin::new(&mut job).poll(&mut cx),
            Poll::Ready(Err(OCamlJobError::Closed))
        );
    }

    #[test]
    fn panic_messages_are_extracted_from_both_payload_types() {
        assert_eq!(panic_message(Box::new("static")), "static");
        assert_eq!(panic_message(Box::new(String::from("owned"))), "owned");
        assert_eq!(
            panic_message(Box::new(7_u8)),
            "panic payload is not a string"
        );
    }

    #[test]
    fn handles_can_move_between_threads() {
        fn assert_send<T: Send>() {}
        fn assert_sync<T: Sync>() {}
        assert_send::<OCamlExecutor>();
        assert_sync::<OCamlExecutor>();
        assert_send::<OCamlExecutorWorker>();
        assert_send::<OCamlJob<String>>();
    }
}
