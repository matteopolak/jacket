// The rule for a relative name that stays inside the folder it is read from, on every platform.
// Extensions/Assets and Extensions/Storage share it, and the hosts in crates/jai-wasm/js repeat it.

// No leading '/', no drive or URL scheme, no '..' or empty component, no backslash and no NUL.
stays_inside :: (path: string) -> bool {
    if !path || path[0] == #char "/" return false;

    start := 0;

    for i: 0..path.count {
        if i < path.count {
            c := path[i];
            if c == #char "\\" || c == #char ":" || c == 0 return false;
            if c != #char "/" continue;
        }

        part := string.{ i - start, path.data + start };
        if !part || part == ".." return false;

        start = i + 1;
    }

    return true;
}
