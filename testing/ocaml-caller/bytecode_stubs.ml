(* Calls Rust exports through their bytecode stubs. The bytecode interpreter
   passes a primitive's arguments directly when there are at most five, and as
   an array with a count when there are more, so both conventions are
   exercised. Each primitive argument reaches the stub as an OCaml value,
   boxed or tagged, whatever its [@unboxed] or [@untagged] attribute. *)

(* The version check, run first, through its bytecode calling convention. *)
external ocaml_interop_check : unit -> unit = "callable_rust_ocaml_interop_check"

let () = ocaml_interop_check ()

external negate : (int64[@unboxed]) -> (int64[@unboxed])
  = "rust_bytecode_negate_byte" "rust_bytecode_negate"

external add2 : int -> int -> int = "rust_bytecode_add2_byte" "rust_bytecode_add2"

external scale : (float[@unboxed]) -> (int32[@unboxed]) -> (float[@unboxed])
  = "rust_bytecode_scale_byte" "rust_bytecode_scale"

external sum5 :
  (int[@untagged]) ->
  (int[@untagged]) ->
  (int[@untagged]) ->
  (int[@untagged]) ->
  (int[@untagged]) ->
  (int[@untagged]) = "rust_bytecode_sum5_byte" "rust_bytecode_sum5"

external add_7ints : int -> int -> int -> int -> int -> int -> int -> int
  = "rust_rust_add_7ints_byte" "rust_rust_add_7ints"

(* Fails with [name] and both values when [actual] is not [expected]. *)
let check name to_string expected actual =
  if actual <> expected then
    failwith
      (Printf.sprintf "%s: expected %s, got %s" name (to_string expected)
         (to_string actual))

let () =
  check "negate (1 argument)" Int64.to_string (-42L) (negate 42L);
  check "add2 (2 arguments)" string_of_int 5 (add2 2 3);
  check "scale (2 arguments)" string_of_float 7.5 (scale 2.5 3l);
  check "sum5 (5 arguments)" string_of_int 15 (sum5 1 2 3 4 5);
  check "add_7ints (7 arguments)" string_of_int 28 (add_7ints 1 2 3 4 5 6 7);
  print_endline "bytecode stubs ok"
