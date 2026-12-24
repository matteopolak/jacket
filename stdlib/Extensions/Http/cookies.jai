// Cookies on the server (RFC 6265): read the ones a request carries and set them on a response.
// The client's cookie jar is in cookie_jar.jai.

// Which requests from other sites carry a cookie (the `SameSite` attribute).
//
// ```jai,skip_on(wasm)
// response := text("ok");
// assert(set_cookie(*response, "session", "abc", .{ same_site = .STRICT }));
// ```
Same_Site :: enum u8 {
    LAX; // links from other sites carry it, their forms and background requests do not
    STRICT; // only requests from your own site carry it
    NONE; // every request carries it; `secure` must stay on
}

// How [set_cookie] sends a cookie. The defaults are the safe ones, so turning a protection off
// is written out.
//
// ```jai,skip_on(wasm)
// // Readable by scripts, sent over plain HTTP too, kept for a day.
// options := Cookie_Options.{ http_only = false, secure = false, max_age = 86400 };
//
// response := text("ok");
// assert(set_cookie(*response, "theme", "dark", options));
// ```
Cookie_Options :: struct {
    path := "/"; // the cookie goes to this path and everything below it
    domain: string; // empty: only the host that set it; else that domain and its subdomains
    max_age := -1; // seconds to keep it; -1: until the browser closes; 0: remove it now
    http_only := true; // scripts in the page cannot read it
    secure := true; // sent over HTTPS only (browsers count `localhost` as secure)
    same_site := Same_Site.LAX;
}

// The value of the request's first cookie called `name` (case matters), and whether it was
// there. Surrounding double quotes are removed; nothing is percent-decoded. A cookie is input
// from the network: check it before trusting it.
//
// ```jai,skip_on(wasm)
// who :: (request: *Request) -> string {
//     session, found := request_cookie(request, "session");
//
//     return ifx found then session else "nobody";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/who", who);
//
//     api := test_client(*app);
//     response, _ := send(api, .{ url = "/who", headers = Header_Field.[.{ name = "Cookie", value = "theme=dark; session=abc" }] });
//     defer close(*response);
//
//     body, _ := read_text(*response);
//     defer free(body);
//
//     assert(body == "abc");
// }
// ```
request_cookie :: (request: *Request, name: string) -> string, bool {
    for request_cookies(request) {
        if it.key == name return it.value, true;
    }

    return "", false;
}

// Every cookie of the request, in the order sent, in temporary storage. A name can appear more
// than once (cookies set for different paths). Pieces without `=` are left out.
//
// ```jai,skip_on(wasm)
// count :: (request: *Request) -> string {
//     return tprint("%", request_cookies(request).count);
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/count", count);
//
//     api := test_client(*app);
//     response, _ := send(api, .{ url = "/count", headers = Header_Field.[.{ name = "Cookie", value = "a=1; b=2" }] });
//     defer close(*response);
//
//     body, _ := read_text(*response);
//     defer free(body);
//
//     assert(body == "2");
// }
// ```
request_cookies :: (request: *Request) -> [] Pair {
    cookies: [..] Pair;
    cookies.allocator = temp;

    for request.headers {
        if !equal_nocase(it.name, "Cookie") continue;

        rest := it.value;

        while rest.count > 0 {
            piece := take_attribute(*rest);
            name, value, found := split_cookie_pair(piece);

            if !found || name.count == 0 continue;

            if value.count >= 2 && value[0] == #char "\"" && value[value.count - 1] == #char "\"" {
                value = slice(value, 1, value.count - 2);
            }

            array_add(*cookies, .{ name, value });
        }
    }

    return cookies;
}

// Adds a `Set-Cookie` header to `response`. Returns false, and adds nothing, for a cookie that
// is not safe or that browsers would drop:
//
// - a name that is not an HTTP token;
// - a value with spaces, quotes, commas, semicolons, backslashes, control or non-ASCII bytes
//   (encode such a value first, for example with [percent_encode]);
// - a path not starting with `/`, or a path or domain with characters that could end it;
// - name and value longer than 4096 bytes together;
// - `same_site = .NONE` without `secure`;
// - a `__Secure-` name without `secure`, or a `__Host-` name without `secure`, path `/` and an
//   empty domain.
//
// ```jai,skip_on(wasm)
// login :: () -> Response {
//     response := text("welcome");
//
//     if !set_cookie(*response, "session", "f3a9c1") return status_only(500);
//
//     return response;
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/login", login);
//
//     api := test_client(*app);
//     response, _ := get(api, "/login");
//     defer close(*response);
//
//     cookie, found := header(*response, "Set-Cookie");
//     assert(found && cookie == "session=f3a9c1; Path=/; HttpOnly; Secure; SameSite=Lax");
// }
// ```
set_cookie :: (response: *Response, name: string, value: string, options := Cookie_Options.{}) -> bool #must {
    if !cookie_allowed(name, value, options) return false;

    builder: String_Builder;
    builder.allocator = temp;

    print_to_builder(*builder, "%=%", name, value);

    if options.path.count print_to_builder(*builder, "; Path=%", options.path);
    if options.domain.count print_to_builder(*builder, "; Domain=%", options.domain);
    if options.max_age >= 0 print_to_builder(*builder, "; Max-Age=%", options.max_age);
    if options.http_only append(*builder, "; HttpOnly");
    if options.secure append(*builder, "; Secure");

    if options.same_site == {
        case .LAX; append(*builder, "; SameSite=Lax");
        case .STRICT; append(*builder, "; SameSite=Strict");
        case .NONE; append(*builder, "; SameSite=None");
    }

    add_header(response, "Set-Cookie", builder_to_string(*builder,, temp));

    return true;
}

// Tells the client to delete the cookie `name`. Pass the `path` and `domain` it was set with,
// or the browser keeps it. Returns false as [set_cookie] does.
//
// ```jai,skip_on(wasm)
// response := text("bye");
// assert(remove_cookie(*response, "session"));
//
// cookie, _ := find_header(response.headers, "Set-Cookie");
// assert(cookie == "session=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax");
// ```
remove_cookie :: (response: *Response, name: string, options := Cookie_Options.{}) -> bool #must {
    removal := options;
    removal.max_age = 0;

    return set_cookie(response, name, "", removal);
}

#scope_module

// Longest name and value together that browsers are bound to keep.
MAX_COOKIE_BYTES :: 4096;

cookie_allowed :: (name: string, value: string, options: Cookie_Options) -> bool {
    if name.count == 0 || name.count + value.count > MAX_COOKIE_BYTES return false;

    for name {
        if !is_token_char(it) return false;
    }

    // cookie-octet, RFC 6265 4.1.1.
    for value {
        if it <= #char " " || it >= 127 || it == #char "\"" || it == #char "," || it == #char ";" || it == #char "\\" return false;
    }

    if options.path.count {
        if options.path[0] != #char "/" return false;

        for options.path {
            if it < #char " " || it >= 127 || it == #char ";" return false;
        }
    }

    for options.domain {
        if !(is_alnum(it) || it == #char "." || it == #char "-") return false;
    }

    if options.same_site == .NONE && !options.secure return false;

    if has_prefix_nocase(name, "__Secure-") && !options.secure return false;

    if has_prefix_nocase(name, "__Host-") {
        if !options.secure || options.path != "/" || options.domain.count return false;
    }

    return true;
}

has_prefix_nocase :: (text: string, prefix: string) -> bool {
    return text.count >= prefix.count && equal_nocase(slice(text, 0, prefix.count), prefix);
}

// The piece of `rest` up to the next `;`, trimmed; `rest` moves past it.
take_attribute :: (rest: *string) -> string {
    semicolon := find_index_from_left(rest.*, #char ";");
    piece := rest.*;

    if semicolon >= 0 {
        piece = slice(rest.*, 0, semicolon);
        rest.* = slice(rest.*, semicolon + 1, rest.count - semicolon - 1);
    } else {
        rest.* = "";
    }

    return trim_ows(piece);
}

// `name=value` split at the first `=`, both trimmed. Without one, the piece is the name.
split_cookie_pair :: (piece: string) -> name: string, value: string, found: bool {
    equals := find_index_from_left(piece, #char "=");

    if equals < 0 return piece, "", false;

    name := trim_ows(slice(piece, 0, equals));
    value := trim_ows(slice(piece, equals + 1, piece.count - equals - 1));

    return name, value, true;
}

trim_ows :: (text: string) -> string {
    result := text;

    while result.count && is_ows(result[0]) {
        result.data += 1;
        result.count -= 1;
    }

    while result.count && is_ows(result[result.count - 1]) result.count -= 1;

    return result;
}
