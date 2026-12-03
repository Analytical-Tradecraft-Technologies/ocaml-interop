(* Links two OCaml libraries whose Rust archives each carry their own copy of
   Rust std and ocaml-interop, and checks that the copies stay separate while
   sharing the one OCaml runtime and the one Boxroot (from ocaml_interop_c).
   See docs/multiple-rust-libraries.md. *)

(** The exception both libraries' Rust raises for a panic. Registered once,
    here; a later change moves it into a shared OCaml module. *)
exception RustPanic of string

let () = Callback.register_exception "rust_panic_exn" (RustPanic "")

(** What each library's bindings provide; see lib_a/two_libraries_a.ml. *)
module type LIBRARY = sig
  val install_panic_hook : unit -> unit
  val panic_count : unit -> int
  val panic : string -> unit
  val catch_own_panic : unit -> bool
  val call_ocaml : (unit -> int) -> int
  val boxroot_check : (unit -> unit) -> int -> bool
  val threads_call_ocaml : int -> (int -> int) -> int
  val thread_exit_order : string -> unit
  val exit_checks : unit -> int * int * int
  val reenter : (int -> int) -> int -> int
  val registered_threads : unit -> int
  val watchdog_start : int -> unit
  val watchdog_stop : unit -> unit
end

module A : LIBRARY = Two_libraries_a
module B : LIBRARY = Two_libraries_b

(** Runs [f] and returns its result with how many panics library A's hook and
    library B's hook each counted meanwhile. *)
let counting_panics f =
  let a = A.panic_count () and b = B.panic_count () in
  let result = f () in
  (result, (A.panic_count () - a, B.panic_count () - b))

(** Checks the panics that each library's hook counted, as (A, B). *)
let check_panics name expected actual =
  Alcotest.(check (pair int int)) (name ^ ": panics counted by (A, B)") expected
    actual

(** Library B installs its hook after A's. If the two archives shared one
    std, B's hook would have replaced A's and would count A's panics too. *)
let test_panic_hooks_are_separate () =
  let caught, panics = counting_panics A.catch_own_panic in
  Alcotest.(check bool) "A caught its panic" true caught;
  check_panics "A's panic" (1, 0) panics;
  let caught, panics = counting_panics B.catch_own_panic in
  Alcotest.(check bool) "B caught its panic" true caught;
  check_panics "B's panic" (0, 1) panics

(** A panic in an exported function of either library reaches OCaml as
    [RustPanic] with the panic's message, and only that library counts it. *)
let test_panics_raise_rust_panic () =
  let (), panics =
    counting_panics (fun () ->
        Alcotest.check_raises "A" (RustPanic "from A") (fun () ->
            A.panic "from A"))
  in
  check_panics "A's panic" (1, 0) panics;
  let (), panics =
    counting_panics (fun () ->
        Alcotest.check_raises "B" (RustPanic "from B") (fun () ->
            B.panic "from B"))
  in
  check_panics "B's panic" (0, 1) panics

(** [Outer] calls into OCaml, which calls [Inner]: [Inner] panics into OCaml,
    and panics and catches that inside itself, then [Outer] unwinds a panic of
    its own. *)
let check_nested name (module Outer : LIBRARY) (module Inner : LIBRARY)
    expected_panics =
  let result, panics =
    counting_panics (fun () ->
        Outer.call_ocaml (fun () ->
            Alcotest.check_raises (name ^ ": inner panic") (RustPanic "inner")
              (fun () -> Inner.panic "inner");
            Alcotest.(check bool)
              (name ^ ": inner caught its panic")
              true (Inner.catch_own_panic ());
            42))
  in
  Alcotest.(check int) (name ^ ": closure result") 42 result;
  check_panics name expected_panics panics

(** Nesting in both directions. *)
let test_nested_calls () =
  check_nested "A calls B" (module A) (module B) (1, 2);
  check_nested "B calls A" (module B) (module A) (2, 1)

(** [Outer] holds Boxroot roots while [Inner] allocates and drops its own,
    and the GC moves everything. *)
let check_boxroot name (module Outer : LIBRARY) (module Inner : LIBRARY) =
  let inner_intact = ref false in
  let outer_intact =
    Outer.boxroot_check
      (fun () ->
        inner_intact := Inner.boxroot_check Gc.compact 1000;
        Gc.full_major ())
      1000
  in
  Alcotest.(check bool) (name ^ ": inner roots intact") true !inner_intact;
  Alcotest.(check bool) (name ^ ": outer roots intact") true outer_intact

(** Boxroot nesting in both directions. *)
let test_boxroot () =
  check_boxroot "A around B" (module A) (module B);
  check_boxroot "B around A" (module B) (module A)

(** How many threads each library spawns. *)
let threads = 8

(** The sum of the squares of [0 .. threads - 1]. *)
let expected_sum = (threads - 1) * threads * ((2 * threads) - 1) / 6

(** Each library's threads call OCaml, and each panics and catches in that
    library first. *)
let test_threads () =
  let sum, panics =
    counting_panics (fun () -> A.threads_call_ocaml threads (fun i -> i * i))
  in
  Alcotest.(check int) "A's threads" expected_sum sum;
  check_panics "A's threads" (threads, 0) panics;
  let sum, panics =
    counting_panics (fun () -> B.threads_call_ocaml threads (fun i -> i * i))
  in
  Alcotest.(check int) "B's threads" expected_sum sum;
  check_panics "B's threads" (0, threads) panics

(** Whether [plan] has any of the steps in [steps]. *)
let has_step plan steps = String.exists (fun c -> String.contains steps c) plan

(** The destructor checks and released roots expected in the library whose
    steps in [plan] are [hold] and [enter]: a check from its root-holding
    thread-local if the plan uses it, one from its probe if the plan enters
    OCaml through the library, which also roots a string to release. *)
let expected_exit plan ~hold ~enter =
  let held = has_step plan (String.make 1 hold ^ String.make 1 enter) in
  let entered = has_step plan (String.make 1 enter) in
  let count b = if b then 1 else 0 in
  (count held + count entered, count entered)

(** Runs [plan] on a new thread from [Driver] (see [thread_exit_order]) and
    checks that every destructor of both libraries found the thread
    registered with OCaml exactly while some library still held it, that
    each library's root was released, and that the thread was unregistered
    once it exited. *)
let check_exit_order name (module Driver : LIBRARY) (module Other : LIBRARY)
    plan =
  let name = Printf.sprintf "%s %S" name plan in
  let registered = A.registered_threads () in
  Alcotest.(check int)
    (name ^ ": both libraries see one count")
    registered (B.registered_threads ());
  let before_driver = Driver.exit_checks () and before_other = Other.exit_checks () in
  Driver.thread_exit_order plan;
  let check_library library (passed0, failed0, roots0) (passed, failed, roots)
      (checks, released) =
    Alcotest.(check int) (Printf.sprintf "%s: %s's failed checks" name library) 0
      (failed - failed0);
    Alcotest.(check int)
      (Printf.sprintf "%s: %s's passed checks" name library)
      checks (passed - passed0);
    Alcotest.(check int)
      (Printf.sprintf "%s: %s's released roots" name library)
      released (roots - roots0)
  in
  check_library "driver" before_driver (Driver.exit_checks ())
    (expected_exit plan ~hold:'h' ~enter:'e');
  check_library "other" before_other (Other.exit_checks ())
    (expected_exit plan ~hold:'H' ~enter:'E');
  Alcotest.(check int)
    (name ^ ": the thread was unregistered")
    registered (A.registered_threads ())

(** Plans whose thread-locals are first used in different orders, so that
    each library's destructors run first, last, or around the other's guard.
    In ["HeE"] the driver's guard registers the thread, but the driver's
    destructors run first because the other library's batch started earlier:
    the other library's probe then runs after the driver's guard is gone,
    and its root holder after both guards are. *)
let exit_plans = [ "e"; "eE"; "Ee"; "HeE"; "hEe"; "eEhH"; "HhEe" ]

(** Every plan, driven by each library. *)
let test_thread_exit_order () =
  List.iter
    (fun plan ->
      check_exit_order "A drives" (module A) (module B) plan;
      check_exit_order "B drives" (module B) (module A) plan)
    exit_plans

(** Squares its argument; registered as the threads' callback. *)
let square i = i * i

(** Calls [square] through library B's [reenter]. *)
let square_via_b i = B.reenter square i

(** Calls [square] through library A's [reenter]. *)
let square_via_a i = A.reenter square i

(** How long [test_concurrent_registration] may take before its watchdog
    aborts the program as deadlocked. *)
let watchdog_seconds = 120

(** Several domains at once, the main one included, each repeatedly: make
    each library spawn threads that register through it, call OCaml, and from
    there enter the other library, which acquires the thread through the
    other copy and takes the shared C's mutex while holding the runtime lock;
    and enter each library from the domain's own thread, which OCaml
    registered. Threads register and unregister on the main domain while
    other threads hold its lock and take the mutex, so a registration that
    waited for the runtime lock while holding the mutex would deadlock, and
    the watchdog would abort the program. *)
let test_concurrent_registration () =
  let registered = A.registered_threads () in
  let rounds = 100 and threads_per_call = 4 in
  let expected = threads_per_call * (threads_per_call - 1) * ((2 * threads_per_call) - 1) / 6 in
  (* Alcotest's checks print through a formatter that only one domain may
     use, so the domains fail with an exception instead, which Domain.join
     raises again on the main domain. *)
  let expect what expected actual =
    if actual <> expected then
      failwith (Printf.sprintf "%s: expected %d, got %d" what expected actual)
  in
  let work () =
    for i = 1 to rounds do
      expect "A's threads via B" expected
        (A.threads_call_ocaml threads_per_call square_via_b);
      expect "B's threads via A" expected
        (B.threads_call_ocaml threads_per_call square_via_a);
      expect "A from a domain's thread" (i * i) (A.reenter square i);
      expect "B from a domain's thread" (i * i) (B.reenter square i)
    done
  in
  A.watchdog_start watchdog_seconds;
  let domains = List.init 3 (fun _ -> Domain.spawn work) in
  work ();
  List.iter Domain.join domains;
  A.watchdog_stop ();
  Alcotest.(check int) "every thread was unregistered" registered
    (A.registered_threads ())

(* B's hook is installed second, so test_panic_hooks_are_separate would see
   it replace A's if the libraries shared one std. *)
let () =
  A.install_panic_hook ();
  B.install_panic_hook ();
  let open Alcotest in
  run "two libraries"
    [
      ( "separate Rust std",
        [
          test_case "Each panic hook sees only its own library's panics"
            `Quick test_panic_hooks_are_separate;
          test_case "A panic in either library raises RustPanic" `Quick
            test_panics_raise_rust_panic;
          test_case "Nested calls panic and unwind in both libraries" `Quick
            test_nested_calls;
        ] );
      ( "shared runtime",
        [
          test_case "Both libraries use the one Boxroot" `Quick test_boxroot;
          test_case "Threads spawned by either library call OCaml" `Quick
            test_threads;
        ] );
      ( "shared thread registration",
        [
          test_case "Threads exit cleanly whichever library's destructors run first"
            `Quick test_thread_exit_order;
          test_case "Domains and threads register through both libraries at once"
            `Quick test_concurrent_registration;
        ] );
    ]
