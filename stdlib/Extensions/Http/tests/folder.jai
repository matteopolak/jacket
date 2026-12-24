// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// `folder_path` and `folder_response`: files below one folder are served, and every way out of
// it, hidden file, link, device name and Windows spelling is the same 404.
#load "support/server_support.jai";

#import "String";
Files :: #import "Extensions/File";

site: string; // the folder that is served; `secret.txt` lies beside it

asset :: (path: Rest("path")) -> Response, Http_Error {
    return folder_response(site, path.value);
}

everything :: (path: Rest("path")) -> Response, Http_Error {
    return folder_response(site, path.value, dotfiles = true);
}

refused_paths :: () {
    refused := string.[
        "", "/", ".", "..", "../secret.txt", "css/../../secret.txt", "css/..", "./index.html", "css/./site.css",
        "/etc/passwd", "css/", "css//site.css", "css", "missing.txt", "index.html/x",
        "..\\secret.txt", "css\\site.css", "C:/Windows/win.ini", "index.html::$DATA", "index.html:stream",
        "%2e%2e/secret.txt", "css%2fsite.css", "index%2ehtml", "a\0b", "a\nb", "a\x7fb",
        ".env", "css/.hidden", ".git/config",
        "index.html.", "index.html ", "css./site.css", "css /site.css",
        "CON", "con", "NUL.txt", "nul.tar.gz", "Aux.css", "PRN ", "COM1", "com9.log", "LPT1 .txt", "COM¹", "CONIN$", "css/NUL",
        "SECRET~1.TXT", "PROGRA~1/x", "a<b", "a>b", "a\"b", "a|b", "a?b", "a*b",
        "\xc0\xae\xc0\xae/secret.txt", "\xff",
        "link-out", "link-in", "link-folder/secret.txt", "link-css/site.css",
    ];

    for refused {
        path, ok := folder_path(site, it);

        check(!ok, "'%' was allowed as %", it, path);
    }

    for string.["index.html", "css/site.css", "console.log", "com.js", "nullable.txt", "a~b.txt", "with space.txt", "héllo.txt"] {
        _, ok := folder_path(site, it);

        check(ok, "'%' was refused", it);
    }

    long := alloc_string(1025);

    defer free(long.data);

    for *long it.* = #char "a";

    _, ok := folder_path(site, long);

    check(!ok, "a long path");

    _, ok = folder_path("", "index.html");
    check(!ok, "an empty folder is not the working directory");

    _, ok = folder_path(site, ".env", dotfiles = true);
    check(ok, "dotfiles on request");

    _, ok = folder_path(site, "..", dotfiles = true);
    check(!ok, "'..' stays refused with dotfiles");
}

served :: (api: *Client) {
    reply := get_path(api, "/site/index.html");

    check(reply.status == 200 && reply.body == "<p>home</p>", "a file: % '%'", reply.status, reply.body);
    check(header_of(reply, "Content-Type") == "text/html; charset=utf-8", "its type: %", header_of(reply, "Content-Type"));
    check(header_of(reply, "X-Content-Type-Options") == "nosniff", "nosniff");

    reply = get_path(api, "/site/css/site.css");
    check(reply.status == 200 && header_of(reply, "Content-Type") == "text/css; charset=utf-8", "below a folder: %", reply.status);

    reply = get_path(api, "/site/with%20space.txt");
    check(reply.status == 200 && reply.body == "spaced", "an escaped space is decoded once: %", reply.status);

    reply = fetch(api, .HEAD, "/site/index.html");
    check(reply.status == 200 && reply.body.count == 0, "HEAD: % '%'", reply.status, reply.body);
    check(header_of(reply, "Content-Length") == "11", "HEAD states the length: %", header_of(reply, "Content-Length"));

    hostile := string.[
        "/site/../secret.txt", "/site/%2e%2e/secret.txt", "/site/%2E%2E%2Fsecret.txt", "/site/..%2fsecret.txt",
        "/site/..%5csecret.txt", "/site/%252e%252e/secret.txt", "/site/%00", "/site/index.html%00.css",
        "/site/.env", "/site/%2eenv", "/site/link-out", "/site/link-folder/secret.txt", "/site/css", "/site/NUL",
        "/site/%2fetc%2fpasswd", "/site/missing", "/site/index.html::$DATA",
    ];

    for hostile {
        reply = get_path(api, it);

        check(reply.status == 404, "%: %", it, reply.status);
        check(find_index_from_left(reply.body, "top secret") < 0 && find_index_from_left(reply.body, "PASSWORD") < 0, "% leaked", it);

        reply = fetch(api, .HEAD, it);
        check(reply.status == 404, "HEAD %: %", it, reply.status);
    }

    reply = get_path(api, "/all/.env");
    check(reply.status == 200 && reply.body == "PASSWORD=1", "dotfiles when asked: %", reply.status);
}

make_site :: (root: string) {
    write :: (path: string, text: string) {
        check(!Files.failed(Files.write_text(path, text)), "writing %", path);
    }

    site = copy_string(Files.join(root, "site"));

    check(!Files.failed(Files.make_dir(Files.join(site, "css"), parents = true)), "folders");
    check(!Files.failed(Files.make_dir(Files.join(site, ".git"))), "folders");

    write(Files.join(root, "secret.txt"), "top secret");
    write(Files.join(site, "index.html"), "<p>home</p>");
    write(Files.join(site, "css", "site.css"), "p {}");
    write(Files.join(site, "css", ".hidden"), "x");
    write(Files.join(site, ".env"), "PASSWORD=1");
    write(Files.join(site, ".git", "config"), "x");
    write(Files.join(site, "with space.txt"), "spaced");

    for string.["console.log", "com.js", "nullable.txt", "a~b.txt", "héllo.txt"] write(Files.join(site, it), "ok");

    // Windows makes a symbolic link only for a user with the right to; without them these names are just missing.
    link :: (name: string, target: string) {
        failure := Files.make_link(name, target);

        if OS == .WINDOWS && failure.error == .DENIED return;

        check(!Files.failed(failure), "linking %", name);
    }

    link(Files.join(site, "link-out"), "../secret.txt");
    link(Files.join(site, "link-in"), "index.html");
    link(Files.join(site, "link-folder"), "..");
    link(Files.join(site, "link-css"), "css");
}

app: App;

main :: () {
    if !supported() return;

    folder := Files.make_temp_dir("jai-http-folder-");

    defer Files.remove_temp_dir(*folder);

    make_site(folder.path);

    get(*app, "/site/{path...}", asset);
    get(*app, "/all/{path...}", everything);

    refused_paths();
    run_app(*app, served);

    finish();
}

//= exit 0
