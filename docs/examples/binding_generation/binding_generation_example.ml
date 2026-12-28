open Generated_bindings

let () =
  let team = { Types.name = "Analysts"; members = [] } in
  assert (Functions.oldest_member team = None);
  let team = Functions.add_member team (Functions.make_person "Ada" 36) in
  let team = Functions.add_member team { name = "Charles"; age = 44 } in

  List.iter
    (fun { Types.name; age } -> Printf.printf "Member: %s (%d)\n%!" name age)
    team.members;

  let oldest = Functions.oldest_member team in
  assert (oldest = Some { Types.name = "Charles"; age = 44 })
