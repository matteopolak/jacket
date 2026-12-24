// One side of a synchronisation: a folder here, or one a server holds.

Peer :: struct {
    name: string;
    scan: (peer: *Peer, known: *Tree) -> Tree, bool;
    read: (peer: *Peer, path: string) -> [] u8, bool;
    write: (peer: *Peer, entry: Entry, data: [] u8) -> bool;
    erase: (peer: *Peer, path: string) -> bool;
}

Folder_Peer :: struct {
    using #as peer: Peer;
    root: string;
}

folder_peer :: (root: string) -> Folder_Peer {
    result: Folder_Peer;
    result.name = root;
    result.root = root;
    result.scan = (peer: *Peer, known: *Tree) -> Tree, bool {
        return scan((cast(*Folder_Peer) peer).root, known);
    };

    result.read = (peer: *Peer, path: string) -> [] u8, bool {
        data, failure := F.read_all(F.join((cast(*Folder_Peer) peer).root, path));
        return data, !F.failed(failure);
    };

    result.write = (peer: *Peer, entry: Entry, data: [] u8) -> bool {
        return store_file((cast(*Folder_Peer) peer).root, entry, data);
    };
    result.erase = (peer: *Peer, path: string) -> bool {
        return remove_file((cast(*Folder_Peer) peer).root, path);
    };

    return result;
}

// Refuses paths that would leave the folder, which a peer over the network could send.
safe_path :: (path: string) -> bool {
    if !path || path[0] == #char "/" || contains(path, "\\") return false;
    for split(path, "/",, temp) if it == ".." || it == "." || !it return false;
    return true;
}

store_file :: (root: string, entry: Entry, data: [] u8) -> bool {
    if !safe_path(entry.path) return false;

    target := F.join(root, entry.path);

    F.make_dir(F.parent(target), parents = true);
    failure := F.write_text(target, cast(string) data);
    if F.failed(failure) {
        log_error("%", F.describe(failure));
        return false;
    }

    F.set_permissions(target, entry.permissions);
    F.set_modified(target, entry.modified);

    return true;
}

remove_file :: (root: string, path: string) -> bool {
    if !safe_path(path) return false;

    failure := F.erase(F.join(root, path));
    if F.failed(failure) && failure.error != .NOT_FOUND {
        log_error("%", F.describe(failure));
        return false;
    }

    // Drop folders that the removal left empty.
    folder := F.parent(path);
    while folder && folder != "." {
        if F.failed(F.erase(F.join(root, folder))) break;
        folder = F.parent(folder);
    }

    return true;
}
