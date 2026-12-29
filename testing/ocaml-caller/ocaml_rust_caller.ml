(* Copyright (c) Viable Systems and TezEdge Contributors
   SPDX-License-Identifier: MIT *)

type movement =
  | Step of int
  | Expand of {
      width : int;
      height : int;
  }
  | RotateLeft
  | RotateRight

type movement_polymorphic =
  [ `Step of int
  | `Expand of int * int
  | `Move of int * int
  | `RotateLeft
  | `RotateRight ]

type point = { x : float; y : float }

(* The exception a Rust panic raises: [Ocaml_interop_c.Rust_panic] when the
   program links ocaml-interop-c, or one this program registers itself when
   it does not. Each build provides its own panic_exception.ml. *)
exception Rust_panic = Panic_exception.Rust_panic

(* Checks the Rust library's copy of ocaml-interop against the shared core,
   before any other call into it; see ocaml_interop::version_check!. *)
external ocaml_interop_check : unit -> unit = "callable_rust_ocaml_interop_check"

let () = ocaml_interop_check ()

module Rust = struct
  (* Tears down the Boxroot that the program's Rust shares. It is C that every
     program using ocaml-interop links: ocaml-interop's build script compiles
     it into the Rust archive in this default build, and the build-once job
     links it from ocaml-interop-c, where it is also Ocaml_interop_c.teardown. *)
  external teardown : unit -> unit = "ocaml_interop_c_teardown"
  external twice : int -> int = "rust_twice"
  external twice_boxed_i64 : int64 -> int64 = "rust_twice_boxed_i64"
  external twice_boxed_i32 : int32 -> int32 = "rust_twice_boxed_i32"
  external twice_boxed_float : float -> float = "rust_twice_boxed_float"

  external twice_unboxed_float : (float[@unboxed]) -> (float[@unboxed])
    = "" "rust_twice_unboxed_float"

  external add_unboxed_floats_noalloc : float -> float -> float
    = "" "rust_add_unboxed_floats_noalloc"
  [@@unboxed] [@@noalloc]

  external return_describe : int -> string = "rust_return_describe"

  external return_same : string -> (bool[@untagged]) -> string
    = "" "rust_return_same"

  external return_unit : int -> (bool[@untagged]) -> unit
    = "" "rust_return_unit"

  external return_noalloc : (float[@unboxed]) -> (float[@unboxed])
    = "" "rust_return_noalloc"
  [@@noalloc]

  type distances = { first : float; second : float }

  external total_distance_noalloc : distances -> (float[@unboxed])
    = "" "rust_total_distance_noalloc"
  [@@noalloc]

  external increment_bytes : bytes -> int -> bytes = "rust_increment_bytes"
  external replace_rooted : string -> string -> string = "rust_replace_rooted"
  external double_point : point -> point = "rust_double_point"
  external make_point : float -> float -> point = "rust_make_point"
  external string_of_bytes : bytes -> string = "rust_string_of_bytes"

  external increment_ints_list : int list -> int list
    = "rust_increment_ints_list"

  external increment_ints_uniform_array :
    int Base.Uniform_array.t -> int Base.Uniform_array.t
    = "rust_increment_ints_uniform_array"

  external increment_floats_uniform_array :
    float Base.Uniform_array.t -> float Base.Uniform_array.t
    = "rust_increment_floats_uniform_array"

  external increment_floats_float_array : floatarray -> floatarray
    = "rust_increment_floats_float_array"

  external make_tuple : string -> int -> string * int = "rust_make_tuple"
  external make_some : string -> string option = "rust_make_some"
  external make_ok : int -> (int, string) result = "rust_make_ok"
  external make_error : string -> (int, string) result = "rust_make_error"
  external sleep_releasing : int -> unit = "rust_sleep_releasing"
  external sleep : int -> unit = "rust_sleep"
  external string_of_movement : movement -> string = "rust_string_of_movement"

  external string_of_polymorphic_movement : movement_polymorphic -> string
    = "rust_string_of_polymorphic_movement"
  external describe_prelude_named :
    [ `None | `Some of int | `Ok | `Err of string ] -> string
    = "rust_describe_prelude_named"
  external labelled_texts : int -> [ `Text of string ] list = "rust_labelled_texts"

  external call_ocaml_closure : (int -> int) -> (int, string) result
    = "rust_call_ocaml_closure"

  external call_ocaml_closures_with_mixed_arguments :
    (string -> string -> string) ->
    (string -> string -> string -> string -> string) ->
    string ->
    string * string = "rust_call_ocaml_closures_with_mixed_arguments"

  external call_ocaml_closure_and_return_exn : (int -> int) -> (int, exn) result
    = "rust_call_ocaml_closure_and_return_exn"

  external rust_rust_add_7ints :
    int -> int -> int -> int -> int -> int -> int -> int
    = "rust_rust_add_7ints_byte" "rust_rust_add_7ints"
  external count_true :
    (bool[@untagged]) -> (bool[@untagged]) -> (bool[@untagged]) ->
    (bool[@untagged]) -> (bool[@untagged]) -> (bool[@untagged]) ->
    (int[@untagged]) = "rust_count_true_byte" "rust_count_true"
  external rust_should_panic_with_message : string -> bool -> unit = "rust_should_panic_with_message"
  external panic_while_releasing_lock : string -> bool -> unit = "rust_panic_while_releasing_lock"
  external release_with_pending_signal : unit -> unit = "rust_release_with_pending_signal"
  external release_completed : unit -> bool = "rust_release_completed"
  external with_domain_lock_in_export : int -> int = "rust_with_domain_lock_in_export"
  external live_heap_bytes : unit -> int = "rust_live_heap_bytes"
  external panic_with_counted_payload : bool -> unit = "rust_panic_with_counted_payload"
  external dropped_panic_payloads : unit -> int = "rust_dropped_panic_payloads"
  type drop_recorder
  external box_drop_recorder : unit -> drop_recorder = "rust_box_drop_recorder"
  external drop_recorder_result : unit -> int = "rust_drop_recorder_result"
  type borrow_counter
  external box_borrow_counter : unit -> borrow_counter = "rust_box_borrow_counter"
  external borrow_until_shared : borrow_counter -> bool = "rust_borrow_until_shared"
  external executor_create : unit -> unit = "rust_executor_create"
  external executor_run : unit -> unit = "rust_executor_run"
  external executor_close : unit -> unit = "rust_executor_close"

  external executor_square_from_threads : int -> int list
    = "rust_executor_square_from_threads"

  external executor_square_async : int -> int list
    = "rust_executor_square_async"

  external executor_job_errors : unit -> string * string
    = "rust_executor_job_errors"
end

let test_twice () = Alcotest.(check int) "Multiply by 2" 20 (Rust.twice 10)

let test_twice_boxed_i64 () =
  Alcotest.(check int64)
    "Multiply by 2 (boxed int64)" 20L (Rust.twice_boxed_i64 10L)

let test_twice_boxed_i32 () =
  Alcotest.(check int32)
    "Multiply by 2 (boxed int32)" 20l (Rust.twice_boxed_i32 10l)

let test_twice_boxed_float () =
  Alcotest.(check (float 0.0))
    "Multiply boxed float by 2" 20.0
    (Rust.twice_boxed_float 10.0)

let test_twice_unboxed_float () =
  Alcotest.(check (float 0.0))
    "Multiply unboxed float by 2" 20.0
    (Rust.twice_unboxed_float 10.0)

let test_add_unboxed_floats_noalloc () =
  Alcotest.(check (float 0.0))
    "Add two unboxed floats" 60.0
    (Rust.add_unboxed_floats_noalloc 10.0 50.0)

let test_return () =
  let check_string = Alcotest.(check string) in
  check_string "Before the end" "negative" (Rust.return_describe (-1));
  check_string "In a loop" "odd, divided by 3" (Rust.return_describe 9);
  check_string "In a match" "zero" (Rust.return_describe 0);
  check_string "At the end" "big" (Rust.return_describe 102);
  check_string "At the end" "other" (Rust.return_describe 7);
  check_string "An argument" "text" (Rust.return_same "text" true);
  check_string "Not the argument" "different" (Rust.return_same "text" false);
  Alcotest.(check bool) "Unit" true (Rust.return_unit 0 true = ());
  Alcotest.(check bool) "Unit" true (Rust.return_unit 1 false = ());
  Alcotest.(check (float 0.0)) "Without allocations" 0.0
    (Rust.return_noalloc (-1.5));
  Alcotest.(check (float 0.0)) "Without allocations" 1.5
    (Rust.return_noalloc 1.5)

let test_total_distance_noalloc () =
  (* Converting the fields allocates in the major heap, which must not have any
     effect in the values that OCaml has in registers and in the minor heap *)
  let total = ref 0.0 in
  let kept = ref [] in
  for i = 1 to 500_000 do
    let first = float_of_int i in
    let distances = { Rust.first; second = first +. 1.0 } in
    total := !total +. Rust.total_distance_noalloc distances;
    if i mod 1000 = 0 then kept := distances :: !kept
  done;
  Alcotest.(check (float 0.0)) "Total" 250_001_000_000.0 !total;
  List.iteri
    (fun i { Rust.first; second } ->
      let expected = float_of_int ((500 - i) * 1000) in
      Alcotest.(check (float 0.0)) "First" expected first;
      Alcotest.(check (float 0.0)) "Second" (expected +. 1.0) second)
    !kept

let test_increment_bytes () =
  let expected = Bytes.of_string "1111111111000000" in
  let result = Rust.increment_bytes (Bytes.of_string "0000000000000000") 10 in
  Alcotest.(check bytes) "Increment first 10 bytes" expected result

(* OCaml bytes need not be UTF-8, but a Rust String must be. Converting
   bytes to a String replaces each invalid sequence with U+FFFD, the same as
   converting an OCaml string. *)
let test_string_of_bytes () =
  Alcotest.(check string)
    "Valid UTF-8 is unchanged" "caf\xc3\xa9"
    (Rust.string_of_bytes (Bytes.of_string "caf\xc3\xa9"));
  Alcotest.(check string)
    "Invalid UTF-8 is replaced" "a\xef\xbf\xbdb"
    (Rust.string_of_bytes (Bytes.of_string "a\xffb"))

(* Exported arguments may be declared [mut] or with an explicit lifetime. *)
let test_mut_and_lifetime_args () =
  Alcotest.(check string)
    "The root holds the replacement" "replacement"
    (Rust.replace_rooted "original" "replacement")

(* OCaml stores a record whose fields are all floats as a flat block of
   unboxed doubles, so converting one must not treat its fields as values. *)
let test_float_record () =
  let made = Rust.make_point 0.5 7.0 in
  Alcotest.(check (pair (float 0.) (float 0.)))
    "Built from Rust" (0.5, 7.0) (made.x, made.y);
  let doubled = Rust.double_point { x = 1.5; y = -2.25 } in
  Alcotest.(check (pair (float 0.) (float 0.)))
    "Both coordinates doubled" (3.0, -4.5) (doubled.x, doubled.y)

let test_increment_ints_list () =
  let expected = [ 1; 2; 3; 4; 5; 6; 7; 8; 9; 10 ] in
  let result = Rust.increment_ints_list [ 0; 1; 2; 3; 4; 5; 6; 7; 8; 9 ] in
  Alcotest.(check (list int)) "Increment ints in list" expected result

let test_increment_ints_uniform_array () =
  let expected = [ 1; 2; 3; 4; 5; 6; 7; 8; 9; 10 ] in
  let result =
    Base.Uniform_array.to_list
      (Rust.increment_ints_uniform_array
         (Base.Uniform_array.of_list [ 0; 1; 2; 3; 4; 5; 6; 7; 8; 9 ]))
  in
  Alcotest.(check (list int)) "Increment ints in uniform array" expected result

let test_increment_floats_uniform_array () =
  let expected = [ 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9.; 10. ] in
  let result =
    Base.Uniform_array.to_list
      (Rust.increment_floats_uniform_array
         (Base.Uniform_array.of_list [ 0.; 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9. ]))
  in
  Alcotest.(check (list (float 0.)))
    "Increment ints in uniform array" expected result

let test_increment_floats_float_array () =
  let expected = [ 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9.; 10. ] in
  let result =
    Float.Array.to_list
      (Rust.increment_floats_float_array
         (Float.Array.of_list [ 0.; 1.; 2.; 3.; 4.; 5.; 6.; 7.; 8.; 9. ]))
  in
  Alcotest.(check (list (float 0.)))
    "Increment ints in uniform array" expected result

let test_make_tuple () =
  let expected = ("fst", 9) in
  let result = Rust.make_tuple "fst" 9 in
  Alcotest.(check (pair string int)) "Make a tuple" expected result

let test_make_some () =
  let expected = Some "some" in
  let result = Rust.make_some "some" in
  Alcotest.(check (option string)) "Make a Some(string)" expected result

let test_make_ok () =
  let expected = Ok 10 in
  let result = Rust.make_ok 10 in
  Alcotest.(check (result int string)) "Make an Ok(int)" expected result

let test_make_error () =
  let expected = Error "error" in
  let result = Rust.make_error "error" in
  Alcotest.(check (result int string)) "Make an Error(string)" expected result

let test_interpret_movement () =
  let expected =
    [ "RotateLeft"; "Step(10)"; "Expand { width: 1, height: 2 }" ]
  in
  let result =
    [
      Rust.string_of_movement RotateLeft;
      Rust.string_of_movement (Step 10);
      Rust.string_of_movement (Expand { height = 2; width = 1 });
    ]
  in
  Alcotest.(check (list string)) "Interpret a variant" expected result

(* Each `Text payload is converted before its variant block is allocated, and
   that allocation can run a minor GC. After a full GC every payload must still
   hold its own string. *)
let test_polymorphic_variant_payload_survives_gc () =
  let count = 100_000 in
  let texts = Rust.labelled_texts count in
  Gc.full_major ();
  Alcotest.(check int) "One variant per item" count (List.length texts);
  List.iteri
    (fun i (`Text text) ->
      let expected = Printf.sprintf "item %d" i in
      if text <> expected then
        Alcotest.failf "Item %d holds %S instead of %S" i text expected)
    texts

(* Polymorphic variant cases may be named like Rust's prelude variants. *)
let test_prelude_named_polymorphic_variant () =
  Alcotest.(check (list string))
    "Each case converts" [ "None"; "Some 5"; "Ok"; "Err no" ]
    (List.map Rust.describe_prelude_named
       [ `None; `Some 5; `Ok; `Err "no" ])

let test_interpret_polymorphic_movement () =
  let expected =
    [ "`RotateLeft"; "`Step(10)"; "`Expand(1, 2)"; "`Move(3, 4)" ]
  in
  let result =
    [
      Rust.string_of_polymorphic_movement `RotateLeft;
      Rust.string_of_polymorphic_movement (`Step 10);
      Rust.string_of_polymorphic_movement (`Expand (1, 2));
      Rust.string_of_polymorphic_movement (`Move (3, 4));
    ]
  in
  Alcotest.(check (list string))
    "Interpret a polymorphic variant" expected result

let test_call_ocaml_closure () =
  let expected = [ Ok 1; Error "some error message"; Error "no message" ] in
  let result =
    [
      Rust.call_ocaml_closure (fun x -> x + 1);
      Rust.call_ocaml_closure (fun _ -> failwith "some error message");
      Rust.call_ocaml_closure (fun _ -> raise Not_found);
    ]
  in
  Alcotest.(check (list (result int string))) "Call a closure" expected result

let test_call_ocaml_closures_with_mixed_arguments () =
  (* The collections happen while Rust has the arguments of the next calls *)
  let concat args =
    Gc.compact ();
    String.concat "," args
  in
  for i = 1 to 20 do
    let text = string_of_int i in
    Alcotest.(check (pair string string))
      "Results"
      (text ^ ",a", String.concat "," [ text; "b"; text; "c" ])
      (Rust.call_ocaml_closures_with_mixed_arguments
         (fun a b -> concat [ a; b ])
         (fun a b c d -> concat [ a; b; c; d ])
         text)
  done

let test_call_ocaml_closure_and_return_exn () =
  let expected =
    [ Ok 1; Error (Failure "some error message"); Error Not_found ]
  in
  let result =
    [
      Rust.call_ocaml_closure_and_return_exn (fun x -> x + 1);
      Rust.call_ocaml_closure_and_return_exn (fun _ ->
          failwith "some error message");
      Rust.call_ocaml_closure_and_return_exn (fun _ -> raise Not_found);
    ]
  in
  let exn = Alcotest.of_pp Base.Exn.pp in
  Alcotest.(check (list (result int exn)))
    "Call a closure and return exn" expected result

(* An export with [bool] arguments and a bytecode stub compiles and passes
   each [bool] through. *)
let test_bool_args_with_bytecode_stub () =
  Alcotest.(check int)
    "Count the true arguments" 4
    (Rust.count_true true false true true false true)

let test_byte_function () =
  let expected = 1 + 2 + 3 + 4 + 5 + 6 + 7 in
  let result = Rust.rust_rust_add_7ints 1 2 3 4 5 6 7 in
  Alcotest.(check int) "Call a bytecode function" expected result

(* The exception registered as "ocaml_interop.rust_panic" is a heap block that
   the GC moves, so Rust must read it from its registration at every panic
   rather than keep a copy. [Rust_panic] was registered at startup and has
   probably been promoted already, so it may not move during the test. The
   test registers, for its duration only, a local exception instead, whose
   constructor starts in the minor heap: a copy taken at the first panic goes
   stale at the next collection. A program that links ocaml-interop-c must
   not do this, because it replaces that registration for every library; the
   test restores it before returning. *)
let test_panic_exception_survives_gc () =
  let module Fresh = struct
    exception Panic of string
  end in
  Callback.register_exception "ocaml_interop.rust_panic" (Fresh.Panic "");
  Fun.protect
    ~finally:(fun () ->
      Callback.register_exception "ocaml_interop.rust_panic" (Rust_panic ""))
    (fun () ->
      let raised message =
        match Rust.rust_should_panic_with_message message true with
        | () -> "no exception"
        | exception Fresh.Panic m -> "Fresh.Panic " ^ m
        | exception Rust_panic m -> "an earlier Rust_panic " ^ m
        | exception Failure m -> "Failure " ^ m
        (* Not printed: a stale constructor can make it unreadable. *)
        | exception _ -> "an unexpected exception"
      in
      Alcotest.(check string)
        "Panic raises the registered exception" "Fresh.Panic before"
        (raised "before");
      Gc.minor ();
      Gc.full_major ();
      Gc.compact ();
      Alcotest.(check string)
        "Panic after a GC raises the same exception" "Fresh.Panic after"
        (raised "after"))

let test_rust_panic_with_message () =
  let panic_message_from_ocaml = "This is a custom panic message" in
  Alcotest.check_raises "Rust function panics with a specific message when bool is true"
    (Rust_panic panic_message_from_ocaml)
    (fun () -> Rust.rust_should_panic_with_message panic_message_from_ocaml true);
  try
    Rust.rust_should_panic_with_message panic_message_from_ocaml false;
    Alcotest.(check pass) "Rust function does not panic when bool is false" () ()
  with
  | Rust_panic msg -> Alcotest.fail ("Expected no panic, but got Rust_panic: " ^ msg)
  | exn -> Alcotest.fail ("Expected no panic, but got unexpected exception: " ^ Printexc.to_string exn)

let test_panic_while_releasing_lock () =
  let panic_message = "Testing panic during lock release" in
  Alcotest.check_raises
    "Rust function panics with specific message while lock released"
    (Rust_panic panic_message)
    (fun () -> Rust.panic_while_releasing_lock panic_message true);
  try
    Rust.panic_while_releasing_lock "This message should not be used in panic" false;
    Alcotest.(check pass)
      "Rust function does not panic while lock released when bool is false"
      () ()
  with
  | Rust_panic msg ->
      Alcotest.fail
        ("Expected no panic (lock released), but got Rust_panic: " ^ msg)
  | exn ->
      Alcotest.fail
        ("Expected no panic (lock released), but got unexpected exception: "
        ^ Printexc.to_string exn)

(* A caught panic is raised as an OCaml exception, which leaves the Rust frame
   without returning. Whatever that frame still owns must be freed before the
   raise, or every panic leaks it. *)
let test_panic_frees_its_message () =
  let message = String.make 4096 'x' in
  let panic () =
    try Rust.rust_should_panic_with_message message true
    with Rust_panic _ -> ()
  in
  (* The first panic sets up state that lives for the whole program. *)
  panic ();
  let before = Rust.live_heap_bytes () in
  let panics = 100 in
  for _ = 1 to panics do
    panic ()
  done;
  let growth = Rust.live_heap_bytes () - before in
  (* Each leaked copy of the message is 4 KiB, so leaking even one copy per
     panic grows Rust's heap by 400 KiB. *)
  if growth >= panics * String.length message / 2 then
    Alcotest.failf "%d panics left %d bytes allocated in Rust" panics growth

let test_panic_drops_its_payload () =
  let before = Rust.dropped_panic_payloads () in
  Alcotest.check_raises "A panic with any payload raises Rust_panic"
    (Rust_panic "Rust panic occurred, but unable to extract panic message.")
    (fun () -> Rust.panic_with_counted_payload true);
  Alcotest.(check int)
    "The panic payload is dropped" (before + 1)
    (Rust.dropped_panic_payloads ())

(* A DynBox is dropped by its finalizer on whichever thread runs the GC, not
   necessarily the thread that boxed the value, so a boxed value must be Send. *)
let test_dynbox_dropped_on_another_thread () =
  let boxing = Thread.create (fun () -> ignore (Rust.box_drop_recorder ())) () in
  Thread.join boxing;
  Gc.full_major ();
  Alcotest.(check int) "Dropped on another thread" 2 (Rust.drop_recorder_result ())

(* Domains run in parallel, so two of them can borrow the same boxed value at
   once, and a boxed value must also be Sync. *)
let test_dynbox_borrowed_from_two_domains () =
  let counter = Rust.box_borrow_counter () in
  let other = Domain.spawn (fun () -> Rust.borrow_until_shared counter) in
  let here = Rust.borrow_until_shared counter in
  let there = Domain.join other in
  Alcotest.(check (pair bool bool)) "Both domains borrowed it at once" (true, true) (here, there)

(* Sleeps on the Rust thread releasing the OCaml runtime lock *)
let test_blocking_section () =
  let before = Unix.gettimeofday () in
  let p = Thread.create (fun () -> Rust.sleep_releasing 500) () in
  Thread.delay 0.01;
  let after = Unix.gettimeofday () in
  Thread.join p;
  let testable =
    if after -. before > 0.2 then
      Alcotest.fail "Blocking section releases the runtime lock"
    else Alcotest.pass
  in
  Alcotest.check testable "Blocking section releases the runtime lock" () ()

(* A raising signal handler must not run while Rust releases the runtime lock,
   because its exception would jump over the Rust frame. It still runs once
   control is back in OCaml. *)
let test_release_defers_pending_signal () =
  (* Windows has no SIGUSR1. *)
  if Sys.win32 then Alcotest.skip ();
  let handled = ref false in
  let previous =
    Sys.signal Sys.sigusr1
      (Sys.Signal_handle
         (fun _ ->
           handled := true;
           raise Exit))
  in
  Fun.protect
    ~finally:(fun () -> Sys.set_signal Sys.sigusr1 previous)
    (fun () ->
      let raised =
        try
          Rust.release_with_pending_signal ();
          (* An allocation in OCaml code is a poll point, where the pending
             handler runs. *)
          for i = 1 to 1_000 do
            ignore (Sys.opaque_identity [ i ])
          done;
          false
        with Exit -> true
      in
      Alcotest.(check bool)
        "Rust frame completed before the handler ran" true
        (Rust.release_completed ());
      Alcotest.(check bool)
        "Handler ran once control was back in OCaml" true (raised && !handled))

(* An OCaml thread runs an OCamlExecutor worker while Rust threads that are not
   registered with OCaml submit jobs calling OCaml functions, waiting for them
   both by blocking and as futures. *)
let test_executor () =
  Callback.register "executor_square" (fun x -> x * x);
  Callback.register "executor_fail" (fun _ -> failwith "executor_fail called");
  Rust.executor_create ();
  let worker = Thread.create Rust.executor_run () in
  Fun.protect
    ~finally:(fun () ->
      (* Dropping the last submitting handle makes the worker return. *)
      Rust.executor_close ();
      Thread.join worker)
    (fun () ->
      let expected = List.init 16 (fun i -> i * i) in
      Alcotest.(check (list int))
        "Blocking waits get every result" expected
        (Rust.executor_square_from_threads 16);
      Alcotest.(check (list int))
        "Awaited jobs get every result" expected
        (Rust.executor_square_async 16);
      let panicked, raised = Rust.executor_job_errors () in
      Alcotest.(check string)
        "A panicking job reports its message"
        "the OCaml job panicked: job panicked on purpose" panicked;
      Alcotest.(check bool)
        "An OCaml exception in a job is reported" true
        (Base.String.is_substring raised ~substring:"executor_fail called"))

(* An exported function already holds the runtime lock, so with_domain_lock
   inside it must fail with a Rust panic instead of waiting for that lock. *)
let test_with_domain_lock_in_export () =
  let outcome =
    match Rust.with_domain_lock_in_export 41 with
    | n -> "returned " ^ string_of_int n
    | exception Rust_panic message -> message
  in
  Alcotest.(check bool)
    "with_domain_lock inside an export panics" true
    (Base.String.is_substring outcome
       ~substring:"already holds the OCaml runtime lock")

(* Sleeps on the Rust thread without releasing the OCaml runtime lock *)
let test_regular_section () =
  let before = Unix.gettimeofday () in
  let p = Thread.create (fun () -> Rust.sleep 500) () in
  Thread.delay 0.01;
  let after = Unix.gettimeofday () in
  Thread.join p;
  let testable =
    if after -. before < 0.5 then Alcotest.fail "Acquires the runtime lock"
    else Alcotest.pass
  in
  Alcotest.check testable "Acquires the runtime lock" () ()

(* Tears Boxroot down once every test has run: twice, to check that the
   second call does nothing, and then checks that Rust can no longer root a
   value. Passing a closure to Rust roots it, which now panics, rather than
   taking a slot from a pool the teardown freed. The program exits next;
   with OCAMLRUNPARAM=c (see ./dune) the runtime first shuts down, which runs
   Boxroot's domain termination hook after the teardown. *)
let teardown_boxroot () =
  Rust.teardown ();
  Rust.teardown ();
  match Rust.call_ocaml_closure succ with
  | _ -> failwith "Rust rooted a value after Boxroot was torn down"
  | exception Rust_panic message
    when Base.String.is_substring message ~substring:"torn down" ->
      ()

let () =
  let open Alcotest in
  (* ~and_exit:false so that teardown_boxroot runs after the tests; a failed
     test then raises instead of exiting. *)
  run ~and_exit:false "Tests"
    [
      ( "basic",
        [
          test_case "Rust.twice" `Quick test_twice;
          test_case "Rust.twice_boxed_i64" `Quick test_twice_boxed_i64;
          test_case "Rust.twice_boxed_i32" `Quick test_twice_boxed_i32;
          test_case "Rust.twice_boxed_float" `Quick test_twice_boxed_float;
          test_case "Rust.twice_unboxed_float" `Quick test_twice_unboxed_float;
          test_case "Unboxed float addition" `Quick test_add_unboxed_floats_noalloc;
          test_case "Early returns" `Quick test_return;
          test_case "Custom float record conversion" `Quick test_total_distance_noalloc;
          test_case "Mixed closure arguments" `Quick
            test_call_ocaml_closures_with_mixed_arguments;
          test_case "Rust.increment_bytes" `Quick test_increment_bytes;
          test_case "mut and lifetime arguments" `Quick
            test_mut_and_lifetime_args;
          test_case "Float record" `Quick test_float_record;
          test_case "Rust.string_of_bytes" `Quick test_string_of_bytes;
          test_case "Rust.increment_ints_list" `Quick test_increment_ints_list;
          test_case "Rust.increment_ints_uniform_array" `Quick
            test_increment_ints_uniform_array;
          test_case "Rust.increment_floats_uniform_array" `Quick
            test_increment_floats_uniform_array;
          test_case "Rust.increment_floats_float_array" `Quick
            test_increment_floats_float_array;
          test_case "Rust.make_tuple" `Quick test_make_tuple;
          test_case "Rust.make_some" `Quick test_make_some;
          test_case "Rust.make_ok" `Quick test_make_ok;
          test_case "Rust.make_error" `Quick test_make_error;
          test_case "Rust.sleep_releasing" `Quick test_blocking_section;
          test_case "Rust.sleep" `Quick test_regular_section;
          test_case "with_domain_lock inside an export" `Quick
            test_with_domain_lock_in_export;
          test_case "Rust.release_with_pending_signal" `Quick
            test_release_defers_pending_signal;
          test_case "OCamlExecutor" `Quick test_executor;
          test_case "Rust.string_of_movement" `Quick test_interpret_movement;
          test_case "Rust.string_of_polymorphic_movement" `Quick
            test_interpret_polymorphic_movement;
          test_case "Prelude-named polymorphic variant" `Quick
            test_prelude_named_polymorphic_variant;
          test_case "Polymorphic variant payload survives a GC" `Quick
            test_polymorphic_variant_payload_survives_gc;
          test_case "Rust.call_ocaml_closure" `Quick test_call_ocaml_closure;
          test_case "Rust.call_ocaml_closure_and_return_exn" `Quick
            test_call_ocaml_closure_and_return_exn;
          test_case "Rust.rust_rust_add_7ints" `Quick test_byte_function;
          test_case "bool arguments with a bytecode stub" `Quick
            test_bool_args_with_bytecode_stub;
          test_case "Rust.rust_should_panic_with_message" `Quick test_rust_panic_with_message;
          test_case "Rust.panic_while_releasing_lock" `Quick test_panic_while_releasing_lock;
          test_case "Rust_panic exception survives a GC" `Quick
            test_panic_exception_survives_gc;
          test_case "A panic frees its message" `Quick
            test_panic_frees_its_message;
          test_case "A panic drops its payload" `Quick
            test_panic_drops_its_payload;
          test_case "A DynBox is dropped on the GC's thread" `Quick
            test_dynbox_dropped_on_another_thread;
          test_case "A DynBox is borrowed from two domains at once" `Quick
            test_dynbox_borrowed_from_two_domains;
        ] );
    ];
  teardown_boxroot ()
