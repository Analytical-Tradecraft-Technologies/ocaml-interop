(* Demonstrates OCamlExecutor: a Rust thread that never registers with the
   OCaml runtime gets OCaml code run for it by an OCaml thread. *)

(* Starts a Rust thread that asks OCaml, through an executor, to build a
   greeting for each name. The calling thread runs the executor's jobs until
   the Rust thread is done, then returns the greetings. *)
external greet_from_rust_thread : string list -> string list
  = "executor_example_greet_from_rust_thread"

let make_greeting name = Printf.sprintf "Hello, %s! (built in OCaml)" name

let () =
  (* The Rust jobs call this through the ocaml! macro. *)
  Callback.register "make_greeting" make_greeting;
  let names = [ "Ada"; "Grace"; "Edsger" ] in
  let greetings = greet_from_rust_thread names in
  List.iter print_endline greetings;
  assert (greetings = List.map make_greeting names)

(* Expected output:
   Hello, Ada! (built in OCaml)
   Hello, Grace! (built in OCaml)
   Hello, Edsger! (built in OCaml)
*)
