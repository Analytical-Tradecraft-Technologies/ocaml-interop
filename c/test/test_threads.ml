(* Checks the shared thread registration count of c/lib/ocaml_interop_threads.c
   on the compiler that builds it, without Rust: on a thread created by C,
   nested acquires keep the thread registered until the last release, which
   unregisters it; threads that OCaml created (the main thread, a systhread,
   another domain's thread) are never unregistered; and releasing more often
   than acquiring aborts. The scenarios themselves are in test_thread_stubs.c. *)

(** Runs the C scenario on a new C thread; returns its first failed check, or
    [""]. *)
external foreign_thread : unit -> string = "test_thread_foreign"

(** Runs the C scenario on the calling OCaml thread; returns its first failed
    check, or [""]. *)
external ocaml_owned_thread : unit -> string = "test_thread_ocaml_owned"

(** Releases the calling thread once more than it acquired it, which aborts. *)
external over_release : unit -> unit = "test_thread_over_release"

(** The argument with which this program runs itself to call [over_release]. *)
let over_release_argument = "over-release"

(** Fails with [name] and the failed check if [result] is not [""]. *)
let check_scenario name result =
  if result <> "" then failwith (Printf.sprintf "%s: %s" name result)

(** Whether [needle] occurs in [haystack]. *)
let contains haystack needle =
  let n = String.length needle and h = String.length haystack in
  let rec from i =
    i + n <= h && (String.sub haystack i n = needle || from (i + 1))
  in
  from 0

(** Runs the OCaml-owned scenario on the calling thread, then uses OCaml on
    that thread: if the scenario had unregistered the thread, the runtime
    would have freed its thread descriptor, and these would crash. *)
let ocaml_owned name =
  check_scenario name (ocaml_owned_thread ());
  Thread.yield ();
  Gc.full_major ();
  ignore (Sys.opaque_identity (List.init 1_000 string_of_int))

(** Runs this program as a child process that releases a thread once too
    often, and checks that the child aborts with the C's message instead of
    exiting normally. *)
let check_over_release_aborts () =
  let stderr_file = Filename.temp_file "test_threads" ".stderr" in
  let fd = Unix.openfile stderr_file [ Unix.O_WRONLY; Unix.O_TRUNC ] 0o600 in
  let pid =
    Unix.create_process Sys.executable_name
      [| Sys.executable_name; over_release_argument |]
      Unix.stdin Unix.stdout fd
  in
  Unix.close fd;
  let _, status = Unix.waitpid [] pid in
  let message = In_channel.with_open_bin stderr_file In_channel.input_all in
  Sys.remove stderr_file;
  (match status with
  | Unix.WEXITED 0 -> failwith "an extra release did not abort"
  | Unix.WEXITED _ | Unix.WSIGNALED _ | Unix.WSTOPPED _ -> ());
  if not (contains message "called more often than ocaml_interop_thread_acquire")
  then failwith ("an extra release aborted with an unexpected message: " ^ message)

let () =
  if Array.length Sys.argv > 1 && Sys.argv.(1) = over_release_argument then (
    over_release ();
    exit 0);
  Callback.register "test_thread_callback" (fun x -> 2 * x);
  check_scenario "C thread" (foreign_thread ());
  ocaml_owned "main thread";
  Thread.join (Thread.create ocaml_owned "OCaml thread");
  Domain.join (Domain.spawn (fun () -> ocaml_owned "other domain's thread"));
  (* The C thread is gone; another can register and unregister in turn. *)
  check_scenario "second C thread" (foreign_thread ());
  check_over_release_aborts ();
  print_endline "ocaml_interop_c threads: all checks passed"
