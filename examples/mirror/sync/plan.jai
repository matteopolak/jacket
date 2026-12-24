// What a two-way synchronisation has to do, from both sides and the last state they agreed on.

Action_Kind :: enum {
    COPY_TO_B;
    COPY_TO_A;
    DELETE_FROM_A;
    DELETE_FROM_B;
    CONFLICT; // both changed: the newer wins and the other is kept beside it
}

Action :: struct {
    kind: Action_Kind;
    path: string;
}

same :: (a: *Entry, b: *Entry) -> bool {
    if !a || !b return !a && !b;
    return a.hash == b.hash;
}

// `base` is what both sides held after the last run.
make_plan :: (a: *Tree, b: *Tree, base: *Tree) -> [..] Action {
    paths: Map.Map(string, bool);

    defer Map.free(*paths);
    for a Map.insert(*paths, it.path, true);
    for b Map.insert(*paths, it.path, true);
    for base Map.insert(*paths, it.path, true);

    actions: [..] Action;

    for _, path: paths {
        in_a := Map.find(a, path);
        in_b := Map.find(b, path);
        before := Map.find(base, path);

        if same(in_a, in_b) continue;

        a_changed := !same(in_a, before);
        b_changed := !same(in_b, before);
        kind: Action_Kind;

        if a_changed && !b_changed {
            kind = ifx in_a then Action_Kind.COPY_TO_B else .DELETE_FROM_B;
        } else if b_changed && !a_changed {
            kind = ifx in_b then Action_Kind.COPY_TO_A else .DELETE_FROM_A;
        } else if !in_a {
            // Deleted on one side and edited on the other: the edit survives.
            kind = .COPY_TO_A;
        } else if !in_b {
            kind = .COPY_TO_B;
        } else {
            kind = .CONFLICT;
        }

        array_add(*actions, .{ kind, path });
    }

    quick_sort(actions, (x, y) => compare_strings(x.path, y.path));

    return actions;
}
