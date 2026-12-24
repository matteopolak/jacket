// A save reads back and is listed until it is deleted, whatever its name and bytes. The driver gives each run its own,
// empty settings folder.

storage_random_name :: (r: *Rng) -> string {
    if chance(r, 4) return gen(r, string);

    pieces := string.["a", "A", "b", " ", ".", "..", "/", "con", "é", ".part", "000000000000", "-"];
    builder: String_Builder;

    for 0..below(r, 6) append(*builder, pieces[below(r, pieces.count)]);

    return builder_to_string(*builder,, temp);
}

fuzz_storage_round_trip :: (r: *Rng) {
    name := storage_random_name(r);
    data := cast([] u8) gen(r, string);
    error := Target.save(name, data);

    if !Target.is_storage_name(name) {
        assert(error == .BAD_NAME, "a name that is not a storage name is refused");
        return;
    }

    // A name that an earlier save uses as a folder, or the other way round.
    if error != .NONE return;

    bytes, load_error := Target.load(name);

    assert(load_error == .NONE && cast(string) bytes == cast(string) data, "a save reads back");

    names, list_error := Target.list();
    listed := false;

    for names if it == name listed = true;

    assert(list_error == .NONE && listed, "a save is listed");
    assert(Target.delete(name) == .NONE, "a save deletes");

    _, load_error = Target.load(name);

    assert(load_error == .NOT_FOUND, "a deleted save is gone");
}
