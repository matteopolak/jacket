// Paths as text. Nothing here touches the disk, except `absolute`, which asks for the working folder.
//
// A path is a string of names separated by `/` (on Windows `\` too). A root is a leading separator, or on Windows a drive
// such as `C:/`. Results are in temporary storage unless the doc says otherwise; copy them to keep them.

// Whether `path` starts at a root, so the working folder does not matter: `/x` everywhere, and `C:/x` or `\x` on
// Windows. `C:x` is not absolute: it is relative to the current folder of drive C.
//
// ```jai
// assert(is_absolute("/usr/bin"));
// assert(!is_absolute("usr/bin"));
// assert(!is_absolute(""));
// ```
is_absolute :: (path: string) -> bool {
    root := root_length(path);

    #if OS == .WINDOWS {
        if windows_prefix_length(path) > 0 return true;
    }

    if root == 0 return false;

    return is_separator(path[root - 1]);
}

// Joins names with one `/` between them. Empty parts are skipped, and a part that is absolute drops everything before
// it, as it would if you changed folder to it. In temporary storage.
//
// ```jai
// assert(join("a", "b", "c.txt") == "a/b/c.txt");
// assert(join("a/", "/b") == "/b");
// assert(join("a/", "b") == "a/b");
// assert(join("", "b") == "b");
// ```
join :: (parts: ..string) -> string {
    result := "";

    for part: parts {
        if part.count == 0 continue;

        if result.count == 0 || is_absolute(part) {
            result = part;
        } else if is_separator(result[result.count - 1]) {
            result = tprint("%1%2", result, part);
        } else {
            result = tprint("%1/%2", result, part);
        }
    }

    return copy_string(result,, temp);
}

// Everything before the last name: `parent("/a/b.txt")` is `/a`. The parent of a root is the root, and of a bare name is
// "". Trailing separators are ignored.
//
// ```jai
// assert(parent("/a/b.txt") == "/a");
// assert(parent("a/b/") == "a");
// assert(parent("b.txt") == "");
// assert(parent("/a") == "/");
// assert(parent("/") == "/");
// ```
parent :: (path: string) -> string {
    root := root_length(path);
    cut := trimmed_end(path, root);

    while cut > root && !is_separator(path[cut - 1]) cut -= 1;

    if cut <= root return slice(path, 0, root);

    while cut > root && is_separator(path[cut - 1]) cut -= 1;

    return slice(path, 0, cut);
}

// The last name of `path`, without its folder: `file_name("/a/b.txt")` is `b.txt`. A root or an empty path gives "".
//
// ```jai
// assert(file_name("/a/b.txt") == "b.txt");
// assert(file_name("a/b/") == "b");
// assert(file_name("/") == "");
// ```
file_name :: (path: string) -> string {
    root := root_length(path);
    end := trimmed_end(path, root);
    start := end;

    while start > root && !is_separator(path[start - 1]) start -= 1;

    return slice(path, start, end - start);
}

// The last name without its extension: `stem("a/b.tar.gz")` is `b.tar`. A name that starts with a dot and has no other
// dot (`.profile`) is all stem.
//
// ```jai
// assert(stem("a/b.tar.gz") == "b.tar");
// assert(stem(".profile") == ".profile");
// assert(stem("noext") == "noext");
// ```
stem :: (path: string) -> string {
    name := file_name(path);
    dot := extension_start(name);

    if dot < 0 return name;

    return slice(name, 0, dot);
}

// The extension of the last name, without the dot: `extension("a/b.tar.gz")` is `gz`. "" when there is none.
//
// ```jai
// assert(extension("a/b.tar.gz") == "gz");
// assert(extension(".profile") == "");
// assert(extension("a.b/c") == "");
// assert(extension("c.") == "");
// ```
extension :: (path: string) -> string {
    name := file_name(path);
    dot := extension_start(name);

    if dot < 0 return "";

    return slice(name, dot + 1, name.count - dot - 1);
}

// `path` with its extension replaced by `new_extension` (given without the dot), or added when there is none. An empty
// `new_extension` removes it. A root or an empty path comes back as it was. In temporary storage.
//
// ```jai
// assert(with_extension("a/b.txt", "md") == "a/b.md");
// assert(with_extension("a/b", "md") == "a/b.md");
// assert(with_extension("a/b.txt", "") == "a/b");
// ```
with_extension :: (path: string, new_extension: string) -> string {
    name := file_name(path);

    if name.count == 0 return path;

    dot := extension_start(name);
    name_start := path.count - trailing_separators(path) - name.count;
    keep := name_start + (ifx dot < 0 then name.count else dot);

    if new_extension.count == 0 return copy_string(slice(path, 0, keep),, temp);

    return tprint("%.%", slice(path, 0, keep), new_extension);
}

// The names of `path` in order, without the root: `components("/a/b/c")` is `a`, `b`, `c`. Empty names (from `//`) are
// left out. The strings point into `path`; the array is in temporary storage.
//
// ```jai
// parts := components("/a//b/c/");
// assert(parts.count == 3 && parts[0] == "a" && parts[2] == "c");
// assert(components("").count == 0);
// ```
components :: (path: string) -> [] string {
    result: [..] string;
    start := root_length(path);
    at := start;

    while at <= path.count {
        if at == path.count || is_separator(path[at]) {
            if at > start array_add(*result, slice(path, start, at - start),, temp);

            start = at + 1;
        }

        at += 1;
    }

    return result;
}

// `path` with `.` names and repeated separators removed and `..` names applied to the name before them, by text alone:
// links are not looked at. A `..` that has nothing before it stays in a relative path and is dropped at a root. An empty
// result is `.`. In temporary storage.
//
// ```jai
// assert(normalize("a/./b//c/../d") == "a/b/d");
// assert(normalize("/../a") == "/a");
// assert(normalize("../a") == "../a");
// assert(normalize("a/..") == ".");
// ```
normalize :: (path: string) -> string {
    root := root_length(path);
    absolute := is_absolute(path);
    kept: [..] string;

    for name: components(path) {
        if name == "." continue;

        if name == ".." {
            if kept.count > 0 && kept[kept.count - 1] != ".." {
                kept.count -= 1;
            } else if !absolute {
                array_add(*kept, name,, temp);
            }

            continue;
        }

        array_add(*kept, name,, temp);
    }

    result := "";

    at := 0;

    while at < root {
        result = tprint("%1%2", result, ifx is_separator(path[at]) then "/" else slice(path, at, 1));
        at += 1;
    }

    // A root such as `//host/share` has no separator of its own after it.
    if kept.count > 0 && result.count > 0 && root > 0 && result[result.count - 1] != #char "/" && result[result.count - 1] != #char ":" result = tprint("%/", result);

    for kept result = ifx it_index == 0 then tprint("%1%2", result, it) else tprint("%1/%2", result, it);

    if result.count == 0 return ".";

    return result;
}

// The path from the folder `base` to `path`, as text: `relative_to("/a/b/c", "/a")` is `b/c`, and
// `relative_to("/a/x", "/a/b")` is `../x`. Both are normalized first. The second result is false when there is no such
// path: one is absolute and the other not, or they are on different roots. Equal paths give `.`. In temporary storage.
//
// ```jai
// result, ok := relative_to("/a/b/c", "/a");
// assert(ok && result == "b/c");
// result, ok = relative_to("/a/x", "/a/b");
// assert(ok && result == "../x");
// _, ok = relative_to("a", "/a");
// assert(!ok);
// ```
relative_to :: (path: string, base: string) -> string, bool {
    if is_absolute(path) != is_absolute(base) return "", false;

    left := normalize(path);
    right := normalize(base);

    if root_of(left) != root_of(right) return "", false;

    a := components(left);
    b := components(right);

    // `.` is the folder both start from, not a name in it.
    if left == "." a.count = 0;
    if right == "." b.count = 0;

    shared := 0;

    while shared < a.count && shared < b.count && a[shared] == b[shared] shared += 1;

    // A base that still has `..` names in it cannot be climbed back out of.
    at := shared;

    while at < b.count {
        if b[at] == ".." return "", false;

        at += 1;
    }

    result := "";

    at = shared;

    while at < b.count {
        result = ifx result.count then tprint("%1/..", result) else "..";
        at += 1;
    }

    at = shared;

    while at < a.count {
        result = ifx result.count then tprint("%1/%2", result, a[at]) else a[at];
        at += 1;
    }

    if result.count == 0 return ".", true;

    return copy_string(result,, temp), true;
}

// Whether `path` is `base` or below it, name by name, so `/ab` is not below `/a`. Both are normalized first.
//
// ```jai
// assert(is_within("/a/b", "/a"));
// assert(is_within("/a", "/a"));
// assert(!is_within("/ab", "/a"));
// assert(!is_within("/a/../b", "/a"));
// ```
is_within :: (path: string, base: string) -> bool {
    relative, ok := relative_to(path, base);

    if !ok return false;
    if relative == "." return true;
    if relative == ".." return false;

    return !(relative.count >= 3 && slice(relative, 0, 3) == "../");
}

// `path` made absolute against the working folder and normalized, by text alone. Fails only when the working folder
// cannot be found. In temporary storage.
//
// ```jai
// result, failure := absolute("x/../y");
// assert(!failed(failure) && is_absolute(result));
// ```
absolute :: (path: string) -> string, Fs_Failure {
    if is_absolute(path) return normalize(path), .{};

    folder, failure := working_directory(,, temp);

    if failed(failure) return "", failure;

    return normalize(join(folder, path)), .{};
}

#scope_module

is_separator :: (byte: u8) -> bool {
    #if OS == .WINDOWS return byte == #char "/" || byte == #char "\\";
    else return byte == #char "/";
}

// The bytes of the root: 1 for `/`, 3 for `C:/`, 2 for `C:` on Windows, else 0.
root_length :: (path: string) -> s64 {
    #if OS == .WINDOWS {
        prefix := windows_prefix_length(path);

        if prefix > 0 return prefix;
    }

    if path.count > 0 && is_separator(path[0]) return 1;

    #if OS == .WINDOWS {
        if path.count >= 2 && path[1] == #char ":" {
            letter := path[0] | 0x20;

            if letter >= #char "a" && letter <= #char "z" {
                if path.count >= 3 && is_separator(path[2]) return 3;

                return 2;
            }
        }
    }

    return 0;
}

#if OS == .WINDOWS {
    // The length of a Windows root that is more than a separator or a drive: an extended-length or device path (`\\?\C:\`,
    // `\\?\UNC\host\share\`, `\\.\COM1`) or a UNC path (`\\host\share`), with the separator after it when there is one.
    // 0 when `path` has none of these.
    windows_prefix_length :: (path: string) -> s64 {
        if path.count < 3 || !is_separator(path[0]) || !is_separator(path[1]) return 0;

        at := 2;
        names := 2;

        if (path[2] == #char "?" || path[2] == #char ".") && path.count >= 4 && is_separator(path[3]) {
            at = 4;
            names = 1;

            if path.count >= at + 3 && (path[at] | 0x20) == #char "u" && (path[at + 1] | 0x20) == #char "n" && (path[at + 2] | 0x20) == #char "c" && (path.count == at + 3 || is_separator(path[at + 3])) {
                at = min(at + 4, path.count);
                names = 2;
            } else if path.count >= at + 2 && path[at + 1] == #char ":" && (path[at] | 0x20) >= #char "a" && (path[at] | 0x20) <= #char "z" {
                at += 2;
                names = 0;
            }
        } else if is_separator(path[2]) {
            return 0;
        }

        while names > 0 && at < path.count {
            while at < path.count && !is_separator(path[at]) at += 1;

            names -= 1;

            if names > 0 && at < path.count at += 1;
        }

        if at < path.count && is_separator(path[at]) at += 1;

        return at;
    }
}

root_of :: (path: string) -> string {
    return slice(path, 0, root_length(path));
}

trailing_separators :: (path: string) -> s64 {
    root := root_length(path);
    end := path.count;

    while end > root && is_separator(path[end - 1]) end -= 1;

    return path.count - end;
}

trimmed_end :: (path: string, root: s64) -> s64 {
    end := path.count;

    while end > root && is_separator(path[end - 1]) end -= 1;

    return end;
}

// Where the extension's dot is in a bare name, or -1: the last dot, unless it starts the name or ends it.
extension_start :: (name: string) -> s64 {
    at := name.count - 1;

    while at > 0 {
        if name[at] == #char "." return ifx at == name.count - 1 then -1 else at;

        at -= 1;
    }

    return -1;
}

slice :: (text: string, start: s64, count: s64) -> string {
    result: string = ---;
    result.data = text.data + start;
    result.count = count;

    return result;
}
