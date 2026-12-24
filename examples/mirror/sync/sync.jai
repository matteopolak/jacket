// Running a plan between two peers and remembering what they agreed on.

Result :: struct {
    copied: int;
    deleted: int;
    conflicts: int;
    failed: int;
}

// No state file means a first run. One that cannot be read would turn deletions back into
// copies, so the run stops instead.
load_state :: (file: string) -> Tree, bool {
    tree: Tree;
    text, failure := F.read_text(file);

    defer free(text);

    if F.failed(failure) {
        if failure.error == .NOT_FOUND return tree, true;

        log_error("%", F.describe(failure));
        return tree, false;
    }

    entries, error := Json.from_json([] Entry, text);
    if error.kind != .NONE {
        log_error("%: %", file, Json.error_text(error));
        return tree, false;
    }

    for entries Map.insert(*tree, it.path, it);

    array_free(entries);

    return tree, true;
}

save_state :: (file: string, tree: *Tree) -> bool {
    entries: [..] Entry;

    defer array_free(entries);
    for tree array_add(*entries, it);

    quick_sort(entries, (x, y) => compare_strings(x.path, y.path));
    text := Json.to_json(entries);

    defer free(text);
    failure := F.write_text(file, text);
    if F.failed(failure) log_error("%", F.describe(failure));

    return !F.failed(failure);
}

transfer :: (from: *Peer, to: *Peer, entry: *Entry, as: string) -> bool {
    data, read := from.read(from, entry.path);
    if !read return false;

    defer free(data.data);
    copy := entry.*;
    copy.path = as;

    return to.write(to, copy, data);
}

conflict_name :: (path: string) -> string {
    extension := F.extension(path);
    if !extension return tprint("%.conflict", path);
    return tprint("%.conflict.%", slice(path, 0, path.count - extension.count - 1), extension);
}

synchronise :: (a: *Peer, b: *Peer, state_file: string, dry_run := false) -> Result, bool {
    result: Result;
    base, loaded := load_state(state_file);

    defer free_tree(*base);
    if !loaded return result, false;

    in_a, scanned_a := a.scan(a, *base);

    defer free_tree(*in_a);
    in_b, scanned_b := b.scan(b, *base);

    defer free_tree(*in_b);
    if !scanned_a || !scanned_b return result, false;

    plan := make_plan(*in_a, *in_b, *base);

    defer array_free(plan);

    for plan {
        print("% %\n", it.kind, it.path);
        if dry_run continue;

        x := Map.find(*in_a, it.path);
        y := Map.find(*in_b, it.path);
        ok: bool;

        if #complete it.kind == {
            case .COPY_TO_B;
                ok = transfer(a, b, x, it.path);
                if ok result.copied += 1;
            case .COPY_TO_A;
                ok = transfer(b, a, y, it.path);
                if ok result.copied += 1;
            case .DELETE_FROM_A;
                ok = a.erase(a, it.path);
                if ok result.deleted += 1;
            case .DELETE_FROM_B;
                ok = b.erase(b, it.path);
                if ok result.deleted += 1;
            case .CONFLICT;
                newer_is_a := x.modified >= y.modified;
                winner := ifx newer_is_a then x else y;
                loser := ifx newer_is_a then y else x;
                winning := ifx newer_is_a then a else b;
                losing := ifx newer_is_a then b else a;
                kept := conflict_name(it.path);

                ok = transfer(losing, losing, loser, kept) && transfer(losing, winning, loser, kept)
                    && transfer(winning, losing, winner, it.path);
                if ok result.conflicts += 1;
        }

        if !ok result.failed += 1;
    }

    if dry_run return result, true;

    // The new base is what both sides hold now, and for a path they still disagree on, what
    // they last agreed on: forgetting that would undo a failed deletion on the next run.
    after_a, again_a := a.scan(a, *in_a);

    defer free_tree(*after_a);
    after_b, again_b := b.scan(b, *in_b);

    defer free_tree(*after_b);
    if !again_a || !again_b return result, false;

    agreed: Tree;

    defer Map.free(*agreed);

    for after_a {
        other := Map.find(*after_b, it.path);
        if other && other.hash == it.hash Map.insert(*agreed, it.path, it);
    }

    for base {
        if !same(Map.find(*after_a, it.path), Map.find(*after_b, it.path)) Map.insert(*agreed, it.path, it);
    }

    return result, save_state(state_file, *agreed) && result.failed == 0;
}
