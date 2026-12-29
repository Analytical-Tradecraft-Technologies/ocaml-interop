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

external is_odd : (int64[@unboxed]) -> (bool[@untagged])
  = "rust_is_odd_byte" "rust_is_odd"

external is_odd_noalloc : (int64[@unboxed]) -> (bool[@untagged])
  = "rust_is_odd_noalloc_byte" "rust_is_odd_noalloc"
[@@noalloc]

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

(* Automatic wrappers for native primitives with no explicit bytecode name. *)
external twice_float : (float[@unboxed]) -> (float[@unboxed])
  = "__ocaml_interop_rust_twice_unboxed_float_byte" "rust_twice_unboxed_float"

external add_floats : (float[@unboxed]) -> (float[@unboxed]) -> (float[@unboxed])
  = "__ocaml_interop_rust_add_unboxed_floats_noalloc_byte"
    "rust_add_unboxed_floats_noalloc"
[@@noalloc]

external return_same : string -> (bool[@untagged]) -> string
  = "__ocaml_interop_rust_return_same_byte" "rust_return_same"

external last_text :
  string list -> unit -> string -> (bool[@untagged]) -> string
  = "__ocaml_interop_rust_last_text_byte" "rust_last_text"

external return_unit : int -> (bool[@untagged]) -> unit
  = "__ocaml_interop_rust_return_unit_byte" "rust_return_unit"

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
  (* Check all the bits of the returned word, including on the native path. *)
  for n = 0 to 1000 do
    let expected = n mod 2 and input = Int64.of_int n in
    check "is_odd" string_of_int expected (Bool.to_int (is_odd input));
    check "is_odd_noalloc" string_of_int expected (Bool.to_int (is_odd_noalloc input))
  done;
  check "automatic float" string_of_float 5.0 (twice_float 2.5);
  check "automatic noalloc" string_of_float 3.75 (add_floats 1.25 2.5);
  check "automatic mixed" Fun.id "text" (return_same "text" true);
  check "automatic mixed" Fun.id "different" (return_same "text" false);
  check "argument patterns" Fun.id "c" (last_text [ "a"; "b"; "c" ] () "ignored" true);

  (* This executable registers no Rust_panic constructor. A panic must
     transfer control to the OCaml handler through Failure in both modes. *)
  (match return_unit 1 true with
   | () -> failwith "panicking export returned normally"
   | exception Failure message -> check "panic fallback" Fun.id "not zero" message);
  return_unit 0 true;
  print_endline "primitive stubs ok"
