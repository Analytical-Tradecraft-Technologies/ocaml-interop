(* A program whose only library is incompatible with the core: the check that
   a library runs from its module initialisation raises, so the program stops
   before reaching its own code. test_version_mismatch.ml runs it and checks
   how it stops. *)

let () = Version_mismatch.check_newer_library_major ()
let () = print_endline "the incompatible library was not stopped"
