(* Tears down the one Boxroot that both libraries' copies of ocaml-interop
   share, through the core's Ocaml_interop_c.teardown, while each library
   holds a root. A teardown cannot be undone, so this is a program of its own,
   separate from two_libraries.ml, and its tests run in order, each relying on
   the state the previous ones left. ./dune runs it twice, the second time
   (except on Windows) with OCAMLRUNPARAM=c, so that the runtime also shuts
   down at exit after the teardown. See "Teardown" in c/README.md. *)

(** What this program uses of each library's bindings; see
    lib_a/two_libraries_a.ml. *)
module type LIBRARY = sig
  val install_panic_hook : unit -> unit
  val call_ocaml : (unit -> int) -> int
  val boxroot_check : (unit -> unit) -> int -> bool
  val registered_threads : unit -> int
end

module A : LIBRARY = Two_libraries_a
module B : LIBRARY = Two_libraries_b

(** Both libraries use Boxroot around a collection and a compaction, so that
    the teardown has pools to free and this thread's Boxroot caches point
    into them. *)
let test_roots_before_teardown () =
  Alcotest.(check bool)
    "A's and B's roots survive a compaction" true
    (A.boxroot_check (fun () -> ignore (B.boxroot_check Gc.compact 100)) 100)

(** The [Invalid_argument] that the teardown raises while another domain
    runs. *)
let other_domains =
  Invalid_argument
    "Ocaml_interop_c.teardown: other domains are still running; join them \
     first"

(** The teardown refuses to run while another domain is running, and leaves
    Boxroot usable. *)
let test_refuses_with_other_domain () =
  let stop = Atomic.make false in
  let other =
    Domain.spawn (fun () ->
        while not (Atomic.get stop) do
          Domain.cpu_relax ()
        done)
  in
  Fun.protect
    ~finally:(fun () ->
      Atomic.set stop true;
      Domain.join other)
    (fun () ->
      Alcotest.check_raises "with another domain running" other_domains
        Ocaml_interop_c.teardown);
  Alcotest.(check bool) "Boxroot still works" true (B.boxroot_check ignore 10)

(** The [Invalid_argument] that the teardown raises while a thread that
    ocaml-interop registered is still registered. *)
let registered_threads_left =
  Invalid_argument
    "Ocaml_interop_c.teardown: threads that ocaml-interop registered with \
     OCaml are still running; stop them first"

(** The teardown refuses to run while a thread that library A registered
    with OCaml, in the count both libraries share, is still registered, and
    leaves Boxroot usable. *)
let test_refuses_with_registered_thread () =
  let registered = B.registered_threads () in
  Two_libraries_a.hold_thread ();
  Fun.protect ~finally:Two_libraries_a.release_thread (fun () ->
      Alcotest.(check int)
        "B sees A's held thread registered" (registered + 1)
        (B.registered_threads ());
      Alcotest.check_raises "with A's thread registered"
        registered_threads_left Ocaml_interop_c.teardown);
  Alcotest.(check int)
    "the held thread was unregistered" registered (B.registered_threads ());
  Alcotest.(check bool) "Boxroot still works" true (A.boxroot_check ignore 10)

(** What the innermost closure returns through both libraries. *)
let through_both = 42

(** The teardown runs on another OCaml thread while this one is inside a
    call into library B, made inside a call into library A: each library
    holds its closure argument in a root across the teardown and drops it
    when its call returns, which must leave the freed pools alone. This
    thread used Boxroot before, so its Boxroot caches point into the freed
    pools, and the runtime's shutdown at exit with OCAMLRUNPARAM=c runs
    Boxroot's domain termination hook on it. Calling the teardown again
    afterwards does nothing. Outcomes are recorded and checked once both calls
    have returned: a failed check inside them would only reach Rust as an
    exception from the closure. *)
let test_teardown_while_roots_are_held () =
  let on_thread = ref (Error "the teardown thread did not run") in
  let again = ref (Error "the closure did not run") in
  let result =
    A.call_ocaml (fun () ->
        B.call_ocaml (fun () ->
            let teardown_on_thread () =
              on_thread :=
                match Ocaml_interop_c.teardown () with
                | () -> Ok ()
                | exception e -> Error (Printexc.to_string e)
            in
            Thread.join (Thread.create teardown_on_thread ());
            (again :=
               match
                 Ocaml_interop_c.teardown ();
                 Ocaml_interop_c.teardown ()
               with
               | () -> Ok ()
               | exception e -> Error (Printexc.to_string e));
            through_both))
  in
  let outcome = Alcotest.(result unit string) in
  Alcotest.check outcome "the teardown on another thread" (Ok ()) !on_thread;
  Alcotest.check outcome "the teardown again on this thread" (Ok ()) !again;
  Alcotest.(check int) "the result through both libraries" through_both result;
  (* Boxroot's scanning hook skips a torn-down Boxroot. *)
  Gc.full_major ();
  Gc.compact ()

(** Whether [message] contains [part]. *)
let contains message part =
  let m = String.length message and p = String.length part in
  let rec from i =
    i + p <= m && (String.sub message i p = part || from (i + 1))
  in
  from 0

(** Whether [Library]'s [boxroot_check], which roots values, panics in its
    Rust with a message saying that Boxroot was torn down. Returns rather
    than checking with Alcotest, whose output only one domain may use. *)
let refuses_to_root (module Library : LIBRARY) =
  match Library.boxroot_check ignore 1 with
  | _ -> false
  | exception Ocaml_interop_c.Rust_panic message -> contains message "torn down"

(** Neither library can root a value after the teardown: it panics rather
    than taking a slot from a freed pool, on this thread, whose Boxroot
    caches still point into the freed pools, and on a new domain's thread,
    which has none. *)
let test_cannot_root_after_teardown () =
  Alcotest.(check bool) "A refuses" true (refuses_to_root (module A));
  Alcotest.(check bool) "B refuses" true (refuses_to_root (module B));
  Alcotest.(check bool)
    "B refuses in a new domain" true
    (Domain.join (Domain.spawn (fun () -> refuses_to_root (module B))))

(** A domain that starts and ends after the teardown runs the domain
    termination hooks, Boxroot's included, on its own thread, and the
    runtime keeps working. *)
let test_domains_after_teardown () =
  let squares =
    Domain.join (Domain.spawn (fun () -> List.init 100 (fun i -> i * i)))
  in
  Alcotest.(check int)
    "a domain's result" 328350
    (List.fold_left ( + ) 0 squares)

(* The panic hooks count panics instead of printing them: every call_ocaml
   panics and catches inside its library, and rooting after the teardown
   panics. *)
let () =
  A.install_panic_hook ();
  B.install_panic_hook ();
  let open Alcotest in
  run "teardown"
    [
      ( "Boxroot teardown through the core",
        [
          test_case "Both libraries use Boxroot" `Quick
            test_roots_before_teardown;
          test_case "Refused while another domain runs" `Quick
            test_refuses_with_other_domain;
          test_case "Refused while a library's thread is registered" `Quick
            test_refuses_with_registered_thread;
          test_case "Torn down while both libraries hold roots, idempotently"
            `Quick test_teardown_while_roots_are_held;
          test_case "No root can be created after the teardown" `Quick
            test_cannot_root_after_teardown;
          test_case "Domains run after the teardown" `Quick
            test_domains_after_teardown;
        ] );
    ]
