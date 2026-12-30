// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

pub mod round_trip;

use ocaml_interop::{
    alloc_error, alloc_ok, BoxRoot, FromOCaml, OCaml, OCamlBytes, OCamlException, OCamlExecutor,
    OCamlExecutorWorker, OCamlFloat, OCamlFloatArray, OCamlInt, OCamlInt32, OCamlInt64, OCamlJob,
    OCamlList, OCamlRef, OCamlRuntime, OCamlUniformArray, ToOCaml,
};
use std::{
    future::Future,
    pin::pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    task::{Context, Poll, Wake, Waker},
    thread, time,
};

#[derive(FromOCaml)]
enum Movement {
    Step {
        #[ocaml(as_ = "OCamlInt")]
        count: i32,
    },
    Expand {
        #[ocaml(as_ = "OCamlInt")]
        width: i64,
        #[ocaml(as_ = "OCamlInt")]
        height: i64,
    },
    RotateLeft,
    RotateRight,
}

/// A record whose fields are all floats, which OCaml stores as a flat block
/// of unboxed doubles.
#[derive(ToOCaml, FromOCaml)]
struct Point {
    x: f64,
    y: f64,
}

/// A polymorphic variant whose case has a single payload, converted by
/// `#[derive(ToOCaml)]`.
#[derive(ToOCaml)]
#[ocaml(polymorphic_variant)]
enum Labelled {
    Text(String),
}

/// A polymorphic variant whose cases share names with Rust's prelude
/// variants, which the derive must not shadow or clash with.
#[derive(FromOCaml)]
#[ocaml(polymorphic_variant)]
enum PreludeNamed {
    None,
    Some(#[ocaml(as_ = "OCamlInt")] i64),
    Ok,
    Err(String),
}

#[derive(FromOCaml)]
#[ocaml(polymorphic_variant)]
enum PolymorphicMovement {
    Step {
        #[ocaml(as_ = "OCamlInt")]
        count: i32,
    },
    Expand {
        #[ocaml(as_ = "OCamlInt")]
        width: i64,
        #[ocaml(as_ = "OCamlInt")]
        height: i64,
    },
    Move(
        #[ocaml(as_ = "OCamlInt")] i64,
        #[ocaml(as_ = "OCamlInt")] i64,
    ),
    RotateLeft,
    RotateRight,
}

#[ocaml_interop::export]
pub fn rust_twice(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<OCamlInt> {
    let num: i64 = num.to_rust();
    unsafe { OCaml::of_i64_unchecked(num * 2) }
}

#[ocaml_interop::export]
pub fn rust_twice_boxed_i64(cr: &mut OCamlRuntime, num: OCaml<OCamlInt64>) -> OCaml<OCamlInt64> {
    let num: i64 = num.to_rust();
    let result = num * 2;
    result.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_twice_boxed_i32(cr: &mut OCamlRuntime, num: OCaml<OCamlInt32>) -> OCaml<OCamlInt32> {
    let num: i32 = num.to_rust();
    let result = num * 2;
    result.to_ocaml(cr)
}

#[ocaml_interop::export(noalloc)]
pub fn rust_add_unboxed_floats_noalloc(_cr: &OCamlRuntime, num: f64, num2: f64) -> f64 {
    num + num2
}

#[ocaml_interop::export]
pub fn rust_twice_boxed_float(cr: &mut OCamlRuntime, num: OCaml<OCamlFloat>) -> OCaml<OCamlFloat> {
    let num: f64 = num.to_rust();
    let result = num * 2.0;
    result.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_twice_unboxed_float(_cr: &mut OCamlRuntime, num: f64) -> f64 {
    num * 2.0
}

#[ocaml_interop::export]
pub fn rust_increment_bytes(
    cr: &mut OCamlRuntime,
    bytes: OCaml<OCamlBytes>,
    first_n: OCaml<OCamlInt>,
) -> OCaml<OCamlBytes> {
    let first_n: i64 = first_n.to_rust();
    let first_n = first_n as usize;
    let mut vec: Vec<u8> = bytes.to_rust();

    for i in 0..first_n {
        vec[i] += 1;
    }

    vec.to_ocaml(cr)
}

/// Converts `bytes` to a Rust `String` and back, so a test can see what the
/// conversion did to bytes that are not valid UTF-8.
#[ocaml_interop::export]
pub fn rust_string_of_bytes(cr: &mut OCamlRuntime, bytes: OCaml<OCamlBytes>) -> OCaml<String> {
    let text: String = bytes.to_rust();
    text.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_increment_ints_list(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlList<OCamlInt>>,
) -> OCaml<OCamlList<OCamlInt>> {
    let mut vec: Vec<i64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_increment_ints_uniform_array(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlUniformArray<OCamlInt>>,
) -> OCaml<OCamlUniformArray<OCamlInt>> {
    let mut vec: Vec<i64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_increment_floats_uniform_array(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlUniformArray<OCamlFloat>>,
) -> OCaml<OCamlUniformArray<OCamlFloat>> {
    let mut vec: Vec<f64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1.;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_increment_floats_float_array(
    cr: &mut OCamlRuntime,
    ints: OCaml<OCamlFloatArray>,
) -> OCaml<OCamlFloatArray> {
    let mut vec: Vec<f64> = ints.to_rust();

    for i in 0..vec.len() {
        vec[i] += 1.;
    }

    vec.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_make_tuple(
    cr: &mut OCamlRuntime,
    fst: OCaml<String>,
    snd: OCaml<OCamlInt>,
) -> OCaml<(String, OCamlInt)> {
    let fst: String = fst.to_rust();
    let snd: i64 = snd.to_rust();
    let tuple = (fst, snd);
    tuple.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_make_some(cr: &mut OCamlRuntime, value: OCaml<String>) -> OCaml<Option<String>> {
    let value: String = value.to_rust();
    let some_value = Some(value);
    some_value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_make_ok(
    cr: &mut OCamlRuntime,
    value: OCaml<OCamlInt>,
) -> OCaml<Result<OCamlInt, String>> {
    let value: i64 = value.to_rust();
    let ok_value: Result<i64, String> = Ok(value);
    ok_value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_make_error(
    cr: &mut OCamlRuntime,
    value: OCaml<String>,
) -> OCaml<Result<OCamlInt, String>> {
    let value: String = value.to_rust();
    let error_value: Result<i64, String> = Err(value);
    error_value.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_sleep_releasing(cr: &mut OCamlRuntime, millis: OCaml<OCamlInt>) {
    let millis: i64 = millis.to_rust();
    cr.releasing_runtime(|| thread::sleep(time::Duration::from_millis(millis as u64)));
}

#[ocaml_interop::export]
pub fn rust_sleep(cr: &mut OCamlRuntime, millis: OCaml<OCamlInt>) {
    let millis: i64 = millis.to_rust();
    thread::sleep(time::Duration::from_millis(millis as u64));
}

#[ocaml_interop::export]
pub fn rust_string_of_movement(cr: &mut OCamlRuntime, movement: OCaml<Movement>) -> OCaml<String> {
    let m = movement.to_rust();
    let s = match m {
        Movement::Step { count } => format!("Step({})", count),
        Movement::Expand { width, height } => {
            format!("Expand {{ width: {width}, height: {height} }}")
        }
        Movement::RotateLeft => "RotateLeft".to_owned(),
        Movement::RotateRight => "RotateRight".to_owned(),
    };
    s.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_string_of_polymorphic_movement(
    cr: &mut OCamlRuntime,
    polymorphic_movement: OCaml<PolymorphicMovement>,
) -> OCaml<String> {
    let pm = polymorphic_movement.to_rust();
    let s = match pm {
        PolymorphicMovement::Step { count } => format!("`Step({})", count),
        PolymorphicMovement::Expand { width, height } => {
            format!("`Expand({}, {})", width, height)
        }
        PolymorphicMovement::Move(x, y) => format!("`Move({}, {})", x, y),
        PolymorphicMovement::RotateLeft => "`RotateLeft".to_owned(),
        PolymorphicMovement::RotateRight => "`RotateRight".to_owned(),
    };
    s.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_call_ocaml_closure(
    cr: &mut OCamlRuntime,
    ocaml_function: BoxRoot<fn(OCamlInt) -> OCamlInt>,
) -> OCaml<Result<OCamlInt, String>> {
    let call_result: Result<i64, String> = ocaml_function
        .try_call(cr, 0i64)
        .map(|call_result| call_result.to_rust())
        .map_err(|exception| exception.message().unwrap_or("no message".to_string()));
    call_result.to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_call_ocaml_closure_and_return_exn(
    cr: &mut OCamlRuntime,
    ocaml_function: BoxRoot<fn(OCamlInt) -> OCamlInt>,
) -> OCaml<Result<OCamlInt, OCamlException>> {
    let call_result: Result<OCaml<OCamlInt>, OCaml<OCamlException>> =
        ocaml_function.try_call(cr, 0i64);

    match call_result {
        Ok(value) => {
            let ocaml_value = value.root();
            alloc_ok(cr, &ocaml_value)
        }
        Err(error) => {
            let ocaml_error = error.root();
            alloc_error(cr, &ocaml_error)
        }
    }
}

/// Counts how many of six `bool` arguments are true. It takes six so that
/// its bytecode stub uses the many-argument convention it is generated for.
#[ocaml_interop::export(bytecode = "rust_count_true_byte")]
pub fn rust_count_true(
    _cr: &mut OCamlRuntime,
    a: bool,
    b: bool,
    c: bool,
    d: bool,
    e: bool,
    f: bool,
) -> isize {
    [a, b, c, d, e, f]
        .into_iter()
        .filter(|&flag| flag)
        .count()
        .try_into()
        .expect("at most six")
}

#[ocaml_interop::export(bytecode = "rust_rust_add_7ints_byte")]
pub fn rust_rust_add_7ints(
    cr: &mut OCamlRuntime,
    int1: OCaml<OCamlInt>,
    int2: OCaml<OCamlInt>,
    int3: OCaml<OCamlInt>,
    int4: OCaml<OCamlInt>,
    int5: OCaml<OCamlInt>,
    int6: OCaml<OCamlInt>,
    int7: OCaml<OCamlInt>,
) -> OCaml<OCamlInt> {
    let int1: i64 = int1.to_rust();
    let int2: i64 = int2.to_rust();
    let int3: i64 = int3.to_rust();
    let int4: i64 = int4.to_rust();
    let int5: i64 = int5.to_rust();
    let int6: i64 = int6.to_rust();
    let int7: i64 = int7.to_rust();
    unsafe { OCaml::of_i64_unchecked(int1 + int2 + int3 + int4 + int5 + int6 + int7) }
}

#[ocaml_interop::export]
pub fn rust_should_panic_with_message(
    cr: &mut OCamlRuntime,
    message: OCaml<String>,
    should_panic: OCaml<bool>,
) {
    let message: String = message.to_rust();
    let should_panic: bool = should_panic.to_rust();
    if should_panic {
        panic!("{message}");
    }
}

#[ocaml_interop::export]
pub fn rust_panic_while_releasing_lock(
    cr: &mut OCamlRuntime,
    message: OCaml<String>,
    should_panic: OCaml<bool>,
) {
    let message_rs: String = message.to_rust();
    let should_panic_rs: bool = should_panic.to_rust();

    cr.releasing_runtime(|| {
        if should_panic_rs {
            // Simulate some work before panicking
            println!("Rust: About to panic while lock is released!");
            panic!("{}", message_rs);
        } else {
            println!("Rust: Executing normally while lock is released.");
        }
    });
}

/// Exports that let OCaml check what a caught panic leaves behind once it has
/// been raised as an OCaml exception.
///
/// Raising transfers control to OCaml without returning, so anything the
/// raising Rust frame still owns at that point is never dropped. These exports
/// make that visible: the allocator counts the bytes Rust has live, and a panic
/// payload with a destructor counts whether it was dropped.
mod panic_cleanup {
    use ocaml_interop::*;
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering},
    };

    /// The system allocator, counting the bytes currently allocated through
    /// it. Only Rust allocations go through here; OCaml's heap and Boxroot
    /// use their own allocators, so the count is exactly what Rust owns.
    struct CountingAllocator;

    /// Bytes currently allocated by Rust code in this test program.
    static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);

    // SAFETY: every call forwards to `System` with the caller's layout, which
    // upholds `GlobalAlloc`'s contract; the counter does not affect the
    // returned memory.
    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = System.alloc(layout);
            if !ptr.is_null() {
                LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
            }
            ptr
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
            System.dealloc(ptr, layout);
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    /// Returns the bytes Rust code currently has allocated.
    #[ocaml_interop::export]
    pub fn rust_live_heap_bytes(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
        let live = i64::try_from(LIVE_BYTES.load(Ordering::Relaxed))
            .expect("live heap bytes fit in an OCaml int");
        unsafe { OCaml::of_i64_unchecked(live) }
    }

    /// How many `CountsDrop` panic payloads have been dropped.
    static DROPPED_PAYLOADS: AtomicUsize = AtomicUsize::new(0);

    /// A panic payload that records when it is dropped.
    struct CountsDrop;

    impl Drop for CountsDrop {
        fn drop(&mut self) {
            DROPPED_PAYLOADS.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Panics with a `CountsDrop` payload when `should_panic` is true, which
    /// OCaml sees as `Rust_panic`.
    #[ocaml_interop::export]
    pub fn rust_panic_with_counted_payload(cr: &mut OCamlRuntime, should_panic: OCaml<bool>) {
        let should_panic: bool = should_panic.to_rust();
        if should_panic {
            std::panic::panic_any(CountsDrop);
        }
    }

    /// Returns how many `CountsDrop` payloads have been dropped so far.
    #[ocaml_interop::export]
    pub fn rust_dropped_panic_payloads(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
        let dropped = i64::try_from(DROPPED_PAYLOADS.load(Ordering::SeqCst))
            .expect("drop count fits in an OCaml int");
        unsafe { OCaml::of_i64_unchecked(dropped) }
    }
}

/// Set by `rust_release_with_pending_signal` after it has re-acquired the
/// runtime lock, so OCaml can tell whether that Rust frame ran to completion.
static RELEASE_COMPLETED: AtomicBool = AtomicBool::new(false);

/// Leaves SIGUSR1 pending, then releases and re-acquires the runtime lock.
///
/// `libc::raise` only runs OCaml's C-level signal handler, which records the
/// signal; the OCaml handler cannot run before a poll point. If releasing the
/// lock ran pending handlers, a raising handler would jump over this frame and
/// `RELEASE_COMPLETED` would stay false.
#[cfg(unix)]
#[ocaml_interop::export]
pub fn rust_release_with_pending_signal(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    RELEASE_COMPLETED.store(false, Ordering::SeqCst);
    // SAFETY: `raise` has no memory-safety preconditions; the OCaml test has
    // installed a handler for SIGUSR1 before calling this function.
    let status = unsafe { libc::raise(libc::SIGUSR1) };
    assert_eq!(status, 0, "raise(SIGUSR1) failed");
    cr.releasing_runtime(|| ());
    RELEASE_COMPLETED.store(true, Ordering::SeqCst);
}

/// Windows has no SIGUSR1. The OCaml test skips there, but its `external`
/// still needs this symbol to link.
#[cfg(not(unix))]
#[ocaml_interop::export]
pub fn rust_release_with_pending_signal(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    panic!("rust_release_with_pending_signal needs SIGUSR1, which this platform lacks");
}

/// Reports whether the last `rust_release_with_pending_signal` call returned.
#[ocaml_interop::export]
pub fn rust_release_completed(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<bool> {
    RELEASE_COMPLETED.load(Ordering::SeqCst).to_ocaml(cr)
}

/// OCaml functions that executor jobs call. The OCaml test registers both
/// with `Callback.register` before starting the executor.
mod executor_callbacks {
    use ocaml_interop::*;

    ocaml! {
        pub fn executor_square(x: OCamlInt) -> OCamlInt;
        pub fn executor_fail(x: OCamlInt) -> OCamlInt;
    }
}

/// The executor under test. `rust_executor_create` fills both slots, the OCaml
/// worker thread takes the worker, and `rust_executor_close` drops the last
/// long-lived submitting handle so the worker returns.
static EXECUTOR: Mutex<Option<OCamlExecutor>> = Mutex::new(None);
static EXECUTOR_WORKER: Mutex<Option<OCamlExecutorWorker>> = Mutex::new(None);

/// Returns a submitting handle, panicking if the executor was not created.
fn executor() -> OCamlExecutor {
    EXECUTOR
        .lock()
        .unwrap()
        .clone()
        .expect("rust_executor_create was not called")
}

#[ocaml_interop::export]
pub fn rust_executor_create(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    let (executor, worker) = OCamlExecutor::create();
    *EXECUTOR.lock().unwrap() = Some(executor);
    *EXECUTOR_WORKER.lock().unwrap() = Some(worker);
}

/// Runs the executor's jobs on the calling OCaml thread until it is closed.
#[ocaml_interop::export]
pub fn rust_executor_run(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    let worker = EXECUTOR_WORKER
        .lock()
        .unwrap()
        .take()
        .expect("rust_executor_create was not called");
    worker.run(cr);
}

#[ocaml_interop::export]
pub fn rust_executor_close(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    EXECUTOR.lock().unwrap().take();
}

/// Submits a job that squares `i` by calling the OCaml `executor_square`.
fn submit_square(executor: &OCamlExecutor, i: i64) -> OCamlJob<i64> {
    executor.submit(move |cr| {
        let squared = executor_callbacks::executor_square(cr, i);
        squared.to_rust(cr)
    })
}

/// Squares `0..n` through the executor on `n` threads that are not registered
/// with OCaml, each getting its job's result with `wait`. The runtime lock is
/// released while those threads run, so the executor's worker thread can take
/// it.
fn square_on_threads(cr: &mut OCamlRuntime, n: i64, wait: fn(OCamlJob<i64>) -> i64) -> Vec<i64> {
    let executor = executor();
    cr.releasing_runtime(|| {
        let threads: Vec<_> = (0..n)
            .map(|i| {
                let executor = executor.clone();
                thread::spawn(move || wait(submit_square(&executor, i)))
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    })
}

/// Polls `future` to completion on the current thread, parking between polls.
/// A stand-in for an async runtime that needs nothing beyond `std`.
fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(thread::Thread);

    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
        thread::park();
    }
}

/// Squares `0..n` from unregistered threads that block on `OCamlJob::wait`.
#[ocaml_interop::export]
pub fn rust_executor_square_from_threads(
    cr: &mut OCamlRuntime,
    n: OCaml<OCamlInt>,
) -> OCaml<OCamlList<OCamlInt>> {
    let n: i64 = n.to_rust();
    square_on_threads(cr, n, |job| job.wait().unwrap()).to_ocaml(cr)
}

/// Squares `0..n` from unregistered threads that await each job as a `Future`.
#[ocaml_interop::export]
pub fn rust_executor_square_async(
    cr: &mut OCamlRuntime,
    n: OCaml<OCamlInt>,
) -> OCaml<OCamlList<OCamlInt>> {
    let n: i64 = n.to_rust();
    square_on_threads(cr, n, |job| block_on(job).unwrap()).to_ocaml(cr)
}

/// Returns the errors of a job that panics in Rust and of a job whose OCaml
/// call raises, formatted with `Display`.
#[ocaml_interop::export]
pub fn rust_executor_job_errors(
    cr: &mut OCamlRuntime,
    _unit: OCaml<()>,
) -> OCaml<(String, String)> {
    let executor = executor();
    let errors = cr.releasing_runtime(|| {
        let panicked = executor.submit(|_| -> i64 { panic!("job panicked on purpose") });
        let raised = executor.submit(|cr| {
            let result = executor_callbacks::executor_fail(cr, 1);
            result.to_rust::<i64>(cr)
        });
        (
            panicked.wait().unwrap_err().to_string(),
            raised.wait().unwrap_err().to_string(),
        )
    });
    errors.to_ocaml(cr)
}

/// Calls `with_domain_lock` from inside an exported function, where this
/// thread already holds the runtime lock. That call must panic, which OCaml
/// sees as `Rust_panic`; if it ever returned, this
/// function would return `x + 1`.
///
/// A watchdog thread ends the process if the nested call has not returned
/// within 30 seconds, so a regression fails the test run instead of hanging
/// it.
#[ocaml_interop::export]
pub fn rust_with_domain_lock_in_export(
    cr: &mut OCamlRuntime,
    x: OCaml<OCamlInt>,
) -> OCaml<OCamlInt> {
    let x: i64 = x.to_rust();
    let (returned, watched) = std::sync::mpsc::channel::<()>();
    thread::spawn(move || {
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            watched.recv_timeout(time::Duration::from_secs(30))
        {
            eprintln!("rust_with_domain_lock_in_export: with_domain_lock deadlocked");
            std::process::exit(1);
        }
    });
    let result: i64 = OCamlRuntime::with_domain_lock(|cr| {
        let incremented: OCaml<OCamlInt> = (x + 1).to_ocaml(cr);
        incremented.to_rust()
    });
    returned.send(()).unwrap();
    result.to_ocaml(cr)
}

mod dynbox_threads {
    use ocaml_interop::*;
    use std::{
        borrow::Borrow,
        sync::atomic::{AtomicU8, AtomicUsize, Ordering},
        thread::{self, ThreadId},
        time::{Duration, Instant},
    };

    /// What happened to the last `DropRecorder`: [`NOT_DROPPED`],
    /// [`DROPPED_ON_CREATING_THREAD`] or [`DROPPED_ON_OTHER_THREAD`].
    static DROP_RECORD: AtomicU8 = AtomicU8::new(NOT_DROPPED);
    const NOT_DROPPED: u8 = 0;
    const DROPPED_ON_CREATING_THREAD: u8 = 1;
    const DROPPED_ON_OTHER_THREAD: u8 = 2;

    /// A boxed value that records whether it is dropped on the thread that
    /// created it.
    struct DropRecorder {
        created_on: ThreadId,
    }

    impl Drop for DropRecorder {
        fn drop(&mut self) {
            let record = if thread::current().id() == self.created_on {
                DROPPED_ON_CREATING_THREAD
            } else {
                DROPPED_ON_OTHER_THREAD
            };
            DROP_RECORD.store(record, Ordering::SeqCst);
        }
    }

    /// Boxes a `DropRecorder` created on the calling thread.
    #[ocaml_interop::export]
    pub fn rust_box_drop_recorder(
        cr: &mut OCamlRuntime,
        _unit: OCaml<()>,
    ) -> OCaml<DynBox<DropRecorder>> {
        DROP_RECORD.store(NOT_DROPPED, Ordering::SeqCst);
        let recorder = DropRecorder {
            created_on: thread::current().id(),
        };
        OCaml::box_value(cr, recorder)
    }

    /// Returns what happened to the last `DropRecorder` (see [`DROP_RECORD`]).
    #[ocaml_interop::export]
    pub fn rust_drop_recorder_result(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
        i64::from(DROP_RECORD.load(Ordering::SeqCst)).to_ocaml(cr)
    }

    /// A boxed value that counts the threads currently borrowing it.
    struct BorrowCounter {
        borrowers: AtomicUsize,
    }

    /// Boxes a `BorrowCounter` with no borrowers.
    #[ocaml_interop::export]
    pub fn rust_box_borrow_counter(
        cr: &mut OCamlRuntime,
        _unit: OCaml<()>,
    ) -> OCaml<DynBox<BorrowCounter>> {
        let counter = BorrowCounter {
            borrowers: AtomicUsize::new(0),
        };
        OCaml::box_value(cr, counter)
    }

    /// Borrows the boxed counter and keeps the borrow for up to five seconds,
    /// until another thread borrows it too. Returns whether one did.
    ///
    /// The wait does not release the runtime lock, so it only ends early when
    /// the other borrower runs in another domain.
    #[ocaml_interop::export]
    pub fn rust_borrow_until_shared(
        cr: &mut OCamlRuntime,
        counter: OCaml<DynBox<BorrowCounter>>,
    ) -> OCaml<bool> {
        let counter: &BorrowCounter = counter.borrow();
        counter.borrowers.fetch_add(1, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut shared = false;
        while !shared && Instant::now() < deadline {
            shared = counter.borrowers.load(Ordering::SeqCst) > 1;
            thread::sleep(Duration::from_millis(1));
        }
        // Stay counted briefly so that the other borrower sees this one too.
        thread::sleep(Duration::from_millis(50));
        counter.borrowers.fetch_sub(1, Ordering::SeqCst);
        shared.to_ocaml(cr)
    }
}

/// Returns `` `Text "item <i>" `` for each `i` below `count`, in order.
///
/// Each payload is a fresh string, and allocating the variant's block can run
/// a minor GC that moves it, so a payload that is not rooted across that
/// allocation ends up pointing at freed memory.
#[ocaml_interop::export]
pub fn rust_labelled_texts(
    cr: &mut OCamlRuntime,
    count: OCaml<OCamlInt>,
) -> OCaml<OCamlList<Labelled>> {
    let count: i64 = count.to_rust();
    let items: Vec<Labelled> = (0..count)
        .map(|i| Labelled::Text(format!("item {i}")))
        .collect();
    items.to_ocaml(cr)
}

/// Re-roots `kept` to `replacement` and returns it. `kept` is declared `mut`
/// because `BoxRoot::keep` needs it, and `replacement` spells out its
/// lifetime: `#[export]` must accept both forms of argument.
#[ocaml_interop::export]
pub fn rust_replace_rooted(
    cr: &mut OCamlRuntime,
    mut kept: BoxRoot<String>,
    replacement: OCaml<'_, String>,
) -> OCaml<String> {
    kept.keep(replacement);
    kept.get(cr)
}

/// Reads `point` and returns it with both coordinates doubled, so a test can
/// check both directions of the float record conversion.
#[ocaml_interop::export]
pub fn rust_double_point(cr: &mut OCamlRuntime, point: OCaml<Point>) -> OCaml<Point> {
    let point: Point = point.to_rust();
    let doubled = Point {
        x: point.x * 2.0,
        y: point.y * 2.0,
    };
    doubled.to_ocaml(cr)
}

/// Builds a `Point` from two OCaml floats, converting only from Rust to OCaml.
#[ocaml_interop::export]
pub fn rust_make_point(
    cr: &mut OCamlRuntime,
    x: OCaml<OCamlFloat>,
    y: OCaml<OCamlFloat>,
) -> OCaml<Point> {
    let point = Point {
        x: x.to_rust(),
        y: y.to_rust(),
    };
    point.to_ocaml(cr)
}

/// Describes a `PreludeNamed` value, so a test can check each case converts.
#[ocaml_interop::export]
pub fn rust_describe_prelude_named(
    cr: &mut OCamlRuntime,
    value: OCaml<PreludeNamed>,
) -> OCaml<String> {
    let description = match value.to_rust() {
        PreludeNamed::None => "None".to_owned(),
        PreludeNamed::Some(n) => format!("Some {n}"),
        PreludeNamed::Ok => "Ok".to_owned(),
        PreludeNamed::Err(message) => format!("Err {message}"),
    };
    description.to_ocaml(cr)
}

/// Negates an `int64`, with a bytecode stub taking one argument.
#[ocaml_interop::export(bytecode = "rust_bytecode_negate_byte")]
pub fn rust_bytecode_negate(_cr: &mut OCamlRuntime, x: i64) -> i64 {
    -x
}

/// Adds two OCaml ints, with a bytecode stub taking two OCaml values.
#[ocaml_interop::export(bytecode = "rust_bytecode_add2_byte")]
pub fn rust_bytecode_add2(
    cr: &mut OCamlRuntime,
    a: OCaml<OCamlInt>,
    b: OCaml<OCamlInt>,
) -> OCaml<OCamlInt> {
    let sum: i64 = a.to_rust::<i64>() + b.to_rust::<i64>();
    sum.to_ocaml(cr)
}

/// Scales `x` by `factor`, with a bytecode stub taking an unboxed float and
/// an untagged int.
#[ocaml_interop::export(bytecode = "rust_bytecode_scale_byte")]
pub fn rust_bytecode_scale(_cr: &mut OCamlRuntime, x: f64, factor: i32) -> f64 {
    x * f64::from(factor)
}

/// Sums five ints, with a bytecode stub taking five arguments: the most the
/// bytecode interpreter passes to a primitive directly.
#[ocaml_interop::export(bytecode = "rust_bytecode_sum5_byte")]
pub fn rust_bytecode_sum5(
    _cr: &mut OCamlRuntime,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    e: isize,
) -> isize {
    a + b + c + d + e
}

// The version check that ocaml_rust_caller.ml and bytecode_stubs.ml run
// first. The default build bundles its own C and links no core, so the check
// passes without one; the build-once CI job links the core
// (testing/prebuilt-caller) and builds with `without-ocamlopt`, where the
// check is required and compares this copy with the core.
ocaml_interop::version_check!(callable_rust);

type Distance = f64;

#[derive(FromOCaml)]
struct AliasedDistances {
    first: Distance,
    second: std::primitive::f64,
}

#[ocaml_interop::export(noalloc)]
pub fn rust_total_aliased_distances(_cr: &OCamlRuntime, distances: OCaml<AliasedDistances>) -> f64 {
    let distances: AliasedDistances = distances.to_rust();
    distances.first + distances.second
}

/// A type that needs an OCaml `float` for its conversion, unlike `f64`.
struct Meters(f64);

unsafe impl FromOCaml<OCamlFloat> for Meters {
    fn from_ocaml(v: OCaml<OCamlFloat>) -> Self {
        Meters(v.to_rust())
    }
}

#[derive(FromOCaml)]
struct Distances {
    #[ocaml(as_ = "OCamlFloat")]
    first: Meters,
    #[ocaml(as_ = "OCamlFloat")]
    second: Meters,
}

#[ocaml_interop::export(noalloc)]
pub fn rust_total_distance_noalloc(_cr: &OCamlRuntime, distances: OCaml<Distances>) -> f64 {
    let distances: Distances = distances.to_rust();
    distances.first.0 + distances.second.0
}

/// The arguments are values that are already rooted, and others that have to be converted.
#[ocaml_interop::export]
#[allow(clippy::type_complexity)]
pub fn rust_call_ocaml_closures_with_mixed_arguments(
    cr: &mut OCamlRuntime,
    concat_2: BoxRoot<fn(String, String) -> String>,
    concat_4: BoxRoot<fn(String, String, String, String) -> String>,
    text: BoxRoot<String>,
) -> OCaml<(String, String)> {
    let text_ref: OCamlRef<String> = &text;
    let result_2: String = match concat_2.try_call(cr, &text, "a") {
        Ok(result) => result.to_rust(),
        Err(exception) => panic!("{:?}", exception.message()),
    };
    let result_4: String = match concat_4.try_call(cr, text_ref, "b", &text_ref, "c".to_owned()) {
        Ok(result) => result.to_rust(),
        Err(exception) => panic!("{:?}", exception.message()),
    };
    (result_2, result_4).to_ocaml(cr)
}

#[ocaml_interop::export(bytecode = "rust_is_odd_byte")]
pub fn rust_is_odd(_cr: &mut OCamlRuntime, num: i64) -> bool {
    num & 1 != 0
}

#[ocaml_interop::export(noalloc, bytecode = "rust_is_odd_noalloc_byte")]
pub fn rust_is_odd_noalloc(_cr: &OCamlRuntime, num: i64) -> bool {
    num & 1 != 0
}

#[ocaml_interop::export]
pub fn rust_return_describe(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<String> {
    let num: i64 = num.to_rust();
    // These ones don't return from the exported function
    let is_even = |n: i64| {
        return n % 2 == 0;
    };
    fn is_big(n: i64) -> bool {
        return n > 100;
    }
    if num < 0 {
        return "negative".to_ocaml(cr);
    }
    for divisor in 2..num {
        if num % divisor == 0 && !is_even(num) {
            return format!("odd, divided by {divisor}").to_ocaml(cr);
        }
    }
    match num {
        0 => return "zero".to_ocaml(cr),
        n if is_big(n) => "big".to_ocaml(cr),
        _ => "other".to_ocaml(cr),
    }
}

#[ocaml_interop::export]
pub fn rust_return_same(cr: &mut OCamlRuntime, text: OCaml<String>, same: bool) -> OCaml<String> {
    if same {
        return text;
    }
    "different".to_ocaml(cr)
}

#[ocaml_interop::export]
pub fn rust_return_unit(cr: &mut OCamlRuntime, counter: BoxRoot<OCamlInt>, unwind: bool) {
    if counter.to_rust::<i64>(cr) == 0 {
        return;
    }
    if unwind {
        panic!("not zero");
    }
}

#[ocaml_interop::export(noalloc)]
pub fn rust_return_noalloc(_cr: &OCamlRuntime, num: f64) -> f64 {
    if num < 0.0 {
        return 0.0;
    }
    num
}

/// Exercise an unnamed runtime and ignored raw, rooted and primitive arguments.
#[ocaml_interop::export]
pub fn rust_last_text(
    _: &mut crate::OCamlRuntime,
    mut texts: OCaml<OCamlList<String>>,
    _: OCaml<()>,
    _: BoxRoot<String>,
    _: bool,
) -> OCaml<String> {
    let mut last = texts.hd().expect("empty list");
    while let Some((text, rest)) = texts.uncons() {
        last = text;
        texts = rest;
    }
    last
}
