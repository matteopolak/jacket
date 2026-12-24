// Serving the files of one folder. The path comes from the network, so everything that could
// lead outside the folder, or to something that is not a plain file in it, is refused.
//
// ```jai,ignore
// asset :: (path: Rest("path")) -> Response, Http_Error {
//     return folder_response("public", path.value);
// }
//
// get(*app, "/assets/{path...}", asset);
// ```

// The file `path` names below `folder`, in temporary storage, or false when it must not be
// served. `path` is relative, with `/` between names, and already percent-decoded (a
// `Rest("name")` value is). It is refused when:
//
// - it is empty, longer than 1024 bytes, not UTF-8, or starts or ends with `/`;
// - a name is empty, `.` or `..`, or starts with `.` (unless `dotfiles` is true);
// - it has a control byte or one of `\ : % < > " | ? *`;
// - a name ends with `.` or a space, is a Windows device such as `CON`, `NUL` or `COM1` (with
//   any extension), or looks like a Windows short name such as `PROGRA~1`;
// - a name below `folder` is a symbolic link or a junction, wherever it points;
// - it does not end at a regular file.
//
// `folder` itself is trusted, and may be a link. The file is checked now and opened later, so
// nobody you do not trust may be able to write in the folder.
//
// - folder: the folder to serve. Not empty.
// - path: the untrusted name of a file below it.
// - dotfiles: whether names starting with `.` may be served.
//
// ```jai,skip_on(wasm)
// _, ok := folder_path("public", "../secret.txt");
// assert(!ok);
//
// _, ok = folder_path("public", "css/.env");
// assert(!ok);
//
// _, ok = folder_path("public", "NUL.txt");
// assert(!ok);
// ```
folder_path :: (folder: string, path: string, dotfiles := false) -> string, bool {
    if folder.count == 0 || !servable_path(path, dotfiles) return "", false;

    full := copy_string(folder,, temp);
    rest := path;

    while rest.count > 0 {
        slash := find_index_from_left(rest, #char "/");
        name := ifx slash >= 0 then slice(rest, 0, slash) else rest;

        rest = ifx slash >= 0 then slice(rest, slash + 1, rest.count - slash - 1) else "";

        full = tprint("%/%", full, name);

        info, failure := Files.stat(full, follow_links = false);
        wanted := ifx rest.count then Files.Kind.DIRECTORY else .FILE;

        if Files.failed(failure) || info.kind != wanted return "", false;
    }

    return full, true;
}

// [file_response] for the file `path` names below `folder`, by the rules of [folder_path]. The
// `Content-Type` comes from the extension, and `X-Content-Type-Options: nosniff` stops browsers
// guessing another. Every refusal, and a file that cannot be opened, is the same 404, so a
// client learns nothing about what is there. A `HEAD` request gets the headers alone.
//
// Route it with a `{name...}` tail and hand over that value, not the raw request path.
//
// - folder: the folder to serve.
// - path: the untrusted name of a file below it.
// - dotfiles: whether names starting with `.` may be served.
//
// ```jai,skip_on(wasm)
// asset :: (path: Rest("path")) -> Response, Http_Error {
//     return folder_response("/nonexistent/public", path.value);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/assets/{path...}", asset);
//
//     api := test_client(*app);
//     response, _ := get(api, "/assets/%2e%2e/%2e%2e/etc/passwd");
//     defer close(*response);
//
//     assert(response.status == 404);
// }
// ```
folder_response :: (folder: string, path: string, dotfiles := false) -> Response, Http_Error {
    full, ok := folder_path(folder, path, dotfiles);

    if !ok return .{}, not_found(FILE_NOT_FOUND);

    response := file_response(full);
    response.source.hidden = true;

    add_header(*response, "X-Content-Type-Options", "nosniff");

    return response, .{};
}

#scope_module

FILE_NOT_FOUND :: "the file does not exist";

#scope_file

MAX_FOLDER_PATH :: 1024;

servable_path :: (path: string, dotfiles: bool) -> bool {
    if path.count == 0 || path.count > MAX_FOLDER_PATH return false;

    at := 0;

    while at < path.count {
        c := path[at];

        if c < 32 || c == 127 return false;

        if c == #char "\\" || c == #char ":" || c == #char "%" || c == #char "<" || c == #char ">" || c == #char "\"" || c == #char "|" || c == #char "?" || c == #char "*" return false;

        _, size := Text.decode(path, at);

        if size == 0 return false;

        at += size;
    }

    start := 0;

    for 0..path.count {
        if it < path.count && path[it] != #char "/" continue;

        if !servable_name(slice(path, start, it - start), dotfiles) return false;

        start = it + 1;
    }

    return true;
}

servable_name :: (name: string, dotfiles: bool) -> bool {
    // An empty name is a leading, trailing or doubled `/`.
    if name.count == 0 || name == "." || name == ".." return false;
    if name[0] == #char "." && !dotfiles return false;

    // Windows drops these, so `secret.` and `secret` would be one file.
    last := name[name.count - 1];

    if last == #char "." || last == #char " " return false;

    for 0..name.count - 2 {
        if name[it] == #char "~" && is_digit(name[it + 1]) return false;
    }

    return !windows_device(name);
}

// `CON`, `nul.txt`, `COM1 .log` and the like open a device, not a file.
windows_device :: (name: string) -> bool {
    dot := find_index_from_left(name, #char ".");
    stem := ifx dot >= 0 then slice(name, 0, dot) else name;

    while stem.count && stem[stem.count - 1] == #char " " stem.count -= 1;

    if equal_nocase(stem, "CON") || equal_nocase(stem, "PRN") || equal_nocase(stem, "AUX") || equal_nocase(stem, "NUL") || equal_nocase(stem, "CONIN$") || equal_nocase(stem, "CONOUT$") return true;

    if stem.count < 4 return false;

    port := slice(stem, 0, 3);

    if !equal_nocase(port, "COM") && !equal_nocase(port, "LPT") return false;

    number := slice(stem, 3, stem.count - 3);

    if number.count == 1 return is_digit(number[0]);

    return number == "¹" || number == "²" || number == "³";
}
