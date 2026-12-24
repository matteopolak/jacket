// The synchroniser between two local folders: what is copied, what is deleted, how conflicts are kept.

#import "Basic";
#import "Extensions/Testing";
F :: #import "Extensions/File";
#import,dir "../sync";

// Two folders and a state file, removed when the test ends.
with_folders :: (body: (a: *Folder_Peer, b: *Folder_Peer, state: string)) {
    root, failure := F.make_temp_dir("mirror-test-");

    require(!F.failed(failure));
    defer F.remove_temp_dir(*root);
    a := folder_peer(copy_string(F.join(root.path, "a"),, temp));
    b := folder_peer(copy_string(F.join(root.path, "b"),, temp));

    F.make_dir(a.root);
    F.make_dir(b.root);
    state := copy_string(F.join(root.path, "state.json"));

    defer free(state);
    body(*a, *b, state);
}

put :: (side: *Folder_Peer, path: string, text: string) {
    full := F.join(side.root, path);
    F.make_dir(F.parent(full), parents = true);
    F.write_text(full, text);
}

read :: (side: *Folder_Peer, path: string) -> string {
    text, _ := F.read_text(F.join(side.root, path),, temp);
    return text;
}

// A folder whose first write and first removal fail, as for a file another program holds open.
Flaky_Peer :: struct {
    using #as peer: Peer;
    inner: *Folder_Peer;
    writes: int;
    erases: int;
}

flaky :: (inner: *Folder_Peer) -> Flaky_Peer {
    result: Flaky_Peer;
    result.inner = inner;
    result.name = inner.name;
    result.scan = (peer: *Peer, known: *Tree) -> Tree, bool {
        inner := (cast(*Flaky_Peer) peer).inner;
        return inner.scan(inner, known);
    };

    result.read = (peer: *Peer, path: string) -> [] u8, bool {
        inner := (cast(*Flaky_Peer) peer).inner;
        return inner.read(inner, path);
    };

    result.write = (peer: *Peer, entry: Entry, data: [] u8) -> bool {
        flaky := cast(*Flaky_Peer) peer;
        flaky.writes += 1;
        return flaky.writes > 1 && flaky.inner.write(flaky.inner, entry, data);
    };

    result.erase = (peer: *Peer, path: string) -> bool {
        flaky := cast(*Flaky_Peer) peer;
        flaky.erases += 1;
        return flaky.erases > 1 && flaky.inner.erase(flaky.inner, path);
    };

    return result;
}

new_files_go_both_ways :: () {
    with_folders((a: *Folder_Peer, b: *Folder_Peer, state: string) {
        put(a, "x/y.txt", "from a");
        put(b, "z.txt", "from b");
        result, ok := synchronise(a, b, state);

        expect(ok);
        expect_equal(result.copied, 2);
        expect_equal(read(b, "x/y.txt"), "from a");
        expect_equal(read(a, "z.txt"), "from b");
    });
} @test

a_deletion_follows :: () {
    with_folders((a: *Folder_Peer, b: *Folder_Peer, state: string) {
        put(a, "d/gone", "1");
        synchronise(a, b, state);
        F.erase(F.join(a.root, "d/gone"));
        result, ok := synchronise(a, b, state);

        expect(ok);

        expect_equal(result.deleted, 1);
        expect(!F.exists(F.join(b.root, "d")));
    });
} @test

both_edited_keeps_both :: () {
    with_folders((a: *Folder_Peer, b: *Folder_Peer, state: string) {
        put(a, "f.txt", "base");
        synchronise(a, b, state);
        put(a, "f.txt", "older");
        F.set_modified(F.join(a.root, "f.txt"), 1000);
        put(b, "f.txt", "newer");
        result, ok := synchronise(a, b, state);

        expect(ok);

        expect_equal(result.conflicts, 1);
        expect_equal(read(a, "f.txt"), "newer");
        expect_equal(read(b, "f.txt"), "newer");
        expect_equal(read(a, "f.conflict.txt"), "older");
        expect_equal(read(b, "f.conflict.txt"), "older");
    });
} @test

a_failed_deletion_is_tried_again :: () {
    with_folders((a: *Folder_Peer, b: *Folder_Peer, state: string) {
        put(a, "f", "1");
        synchronise(a, b, state);
        F.erase(F.join(a.root, "f"));
        held := flaky(b);
        result, ok := synchronise(a, *held, state);

        expect(!ok);
        expect_equal(result.failed, 1);
        result, ok = synchronise(a, *held, state);

        expect(ok);
        expect_equal(result.deleted, 1);
        expect(!F.exists(F.join(a.root, "f")));
        expect(!F.exists(F.join(b.root, "f")));
    });
} @test

a_failed_copy_is_not_a_conflict :: () {
    with_folders((a: *Folder_Peer, b: *Folder_Peer, state: string) {
        put(a, "f", "1");
        synchronise(a, b, state);
        put(a, "f", "edited");
        held := flaky(b);
        result, ok := synchronise(a, *held, state);

        expect(!ok);
        expect_equal(result.failed, 1);
        result, ok = synchronise(a, *held, state);

        expect(ok);
        expect_equal(result.copied, 1);
        expect_equal(result.conflicts, 0);
        expect_equal(read(b, "f"), "edited");
    });
} @test

a_damaged_state_file_stops_the_run :: () {
    with_folders((a: *Folder_Peer, b: *Folder_Peer, state: string) {
        put(a, "f", "1");
        F.write_text(state, "[{\"path\": ");
        result, ok := synchronise(a, b, state);

        expect(!ok);
        expect_equal(result.copied, 0);
        expect(!F.exists(F.join(b.root, "f")));
    });
} @test

a_path_cannot_leave_the_folder :: () {
    expect(!safe_path("../x"));
    expect(!safe_path("/x"));
    expect(!safe_path("a/../../x"));
    expect(safe_path("a/b.txt"));
} @test
