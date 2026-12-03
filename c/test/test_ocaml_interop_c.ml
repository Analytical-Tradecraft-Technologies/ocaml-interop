(* Checks the per-version C on the compiler that builds it: Boxroot roots keep
   values alive and up to date across minor and major collections, compaction,
   and several domains, the ocaml-sys helpers read and write floats, and the
   runtime helper reports that the runtime has started, from the main domain
   and from another. *)

external root : string -> int = "test_root_create"
external get : int -> string = "test_root_get"
external modify : int -> string -> unit = "test_root_modify"
external delete : int -> unit = "test_root_delete"
external double_val_twice : float -> float = "test_double_val_twice"
external double_field : float array -> int -> float = "test_double_field"

external store_double_field : float array -> int -> float -> unit
  = "test_store_double_field"

external runtime_started : unit -> bool = "test_runtime_started"

let check what ok = if not ok then failwith ("check failed: " ^ what)

(* Roots fresh (minor-heap) strings, collects and compacts, then checks every
   root still holds its own value; repeats after moving half of them to new
   strings. Returns after deleting every root. *)
let exercise_roots ~prefix ~count =
  let expected i = Printf.sprintf "%s-%d" prefix i in
  let ids = Array.init count (fun i -> root (expected i)) in
  Gc.full_major ();
  Gc.compact ();
  Array.iteri (fun i id -> check "rooted value survives a GC" (get id = expected i)) ids;
  Array.iteri (fun i id -> if i mod 2 = 0 then modify id (expected i ^ "-moved")) ids;
  Gc.minor ();
  Gc.full_major ();
  Array.iteri
    (fun i id ->
      let want = if i mod 2 = 0 then expected i ^ "-moved" else expected i in
      check "modified root survives a GC" (get id = want))
    ids;
  Array.iter delete ids

let () =
  exercise_roots ~prefix:"main" ~count:1_000;
  List.init 4 (fun d ->
      Domain.spawn (fun () ->
          exercise_roots ~prefix:(Printf.sprintf "domain%d" d) ~count:1_000))
  |> List.iter Domain.join;
  check "Double_val" (double_val_twice 1.25 = 2.5);
  let floats = [| 0.5; 1.5; 2.5 |] in
  check "Double_flat_field" (double_field floats 1 = 1.5);
  store_double_field floats 2 9.75;
  check "Store_double_flat_field" (floats.(2) = 9.75);
  check "runtime started (main domain)" (runtime_started ());
  check "runtime started (other domain)"
    (Domain.join (Domain.spawn runtime_started));
  print_endline "ocaml_interop_c: all checks passed"
