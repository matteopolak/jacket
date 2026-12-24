// What is in a folder: every file with its size, mode and content hash.

STATE_NAME :: ".mirror-state.json";

Entry :: struct {
    path: string; // relative, with `/`
    size: s64;
    modified: s64; // nanoseconds since 1970
    permissions: u32;
    hash: string; // SHA-256 as hex
}

Tree :: Map.Map(string, Entry);

free_tree :: (tree: *Tree) {
    for tree {
        free(it.path);
        free(it.hash);
    }

    Map.free(tree);
}

// Files whose size and time match `known` keep its hash, so an unchanged tree reads no contents.
scan :: (root: string, known: *Tree = null) -> Tree, bool {
    tree: Tree;
    listed, failure, _ := F.list(root, .{ recursive = true });

    defer F.free_entries(listed);

    if F.failed(failure) {
        log_error("%", F.describe(failure));
        return tree, false;
    }

    for listed {
        if it.kind != .FILE continue;
        if it.path == STATE_NAME || contains(it.path, ".mirror-tmp") continue;

        full := F.join(root, it.path);
        info, stat_failure := F.stat(full);

        // Removed since it was listed.
        if F.failed(stat_failure) continue;

        entry := Entry.{ size = info.size, modified = info.modified_ns, permissions = info.permissions };
        old := ifx known then Map.find(known, it.path) else null;

        if old && old.size == info.size && old.modified == info.modified_ns {
            entry.hash = copy_string(old.hash);
        } else {
            sum, digest_failure := digest_file(.SHA256, full);
            if F.failed(digest_failure) continue;
            entry.hash = copy_string(to_hex(sum));
        }

        entry.path = copy_string(it.path);
        Map.insert(*tree, entry.path, entry);
    }

    return tree, true;
}
