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
    ]
