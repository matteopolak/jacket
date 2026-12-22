// Compile-time HTML components and a concurrent static-site writer.
// @experimental
// Templates preserve literal bytes and escape value holes for their HTML context. In an attribute that holds a URL
// (`href`, `src`, `action` and the like), a value that would make a `javascript:`, `vbscript:` or script-carrying
// `data:` URL is replaced by `about:invalid` when the page is written, and logged; an `Html` value is taken as safe.
//
// ```jai
// out: Out;
// defer free(*out);
// title := "A & B";
// html(*out, "<h1>{title}</h1>");
// assert(as_string(*out) == "<h1>A &amp; B</h1>");
// ```

// test: skip_on(.WASM, reason = "Web uses OS threads and files")

// Markup that the caller has checked is safe for its insertion context.
// ```jai
// safe := cast(Html) ("<br>");
// assert(cast(string) safe == "<br>");
// ```
Html :: #type,distinct string;

// Reusable page storage. Do not copy it after use; each rendering thread owns one.
// Borrow link strings until the next append; the link list expires at reset.
// Disable `record_links` to skip recording.
// ```jai
// out: Out;
// defer free(*out);
// append(*out, "hello");
// reset(*out);
// assert(bytes(*out).count == 0);
// ```
Out :: struct {
    data: [..] u8;
    links: [..] string;
    record_links := true;
    recorder: Link_Recorder; // link bookkeeping; use `links`, not this
}

// Clears a page while retaining array capacity for the next page.
// ```jai
// out: Out;
// defer free(*out);
// append(*out, "old");
// reset(*out);
// append(*out, "new");
// assert(as_string(*out) == "new");
// ```
reset :: (out: *Out) {
    out.data.count = 0;
    out.links.count = 0;
    out.recorder.offsets.count = 0;
    out.recorder.bytes.count = 0;
    out.recorder.start = 0;
}

// Releases the page's storage and zeroes the page.
// ```jai
// out: Out;
// append(*out, "page");
// free(*out);
// assert(bytes(*out).count == 0);
// ```
free :: (out: *Out) {
    array_free(out.data);
    array_free(out.links);
    array_free(out.recorder.offsets);
    array_free(out.recorder.bytes);

    out.* = .{};
}

// Appends bytes verbatim; use html or the escaping helpers for untrusted text.
// ```jai
// out: Out;
// defer free(*out);
// append(*out, "<br>");
// assert(as_string(*out) == "<br>");
// ```
append :: (out: *Out, s: string) {
    array_add(*out.data, ..(cast([] u8) s));
}

// Appends a byte slice verbatim.
// ```jai
// out: Out;
// defer free(*out);
// data := u8.[65, 66];
// append(*out, data);
// assert(as_string(*out) == "AB");
// ```
append :: (out: *Out, data: [] u8) {
    append(out, cast(string) data);
}

// Appends checked markup.
// ```jai
// out: Out;
// defer free(*out);
// append_html(*out, cast(Html) ("<br>"));
// assert(as_string(*out) == "<br>");
// ```
append_html :: (out: *Out, s: Html) {
    append(out, cast(string) s);
}

// A borrowed contiguous view, valid until the next append, reset or deinit.
// ```jai
// out: Out;
// defer free(*out);
// append(*out, "abc");
// assert(bytes(*out).count == 3);
// ```
bytes :: (out: *Out) -> [] u8 {
    return out.data;
}

// A borrowed string with the same lifetime as `bytes`; nothing is copied.
// ```jai
// out: Out;
// defer free(*out);
// append(*out, "abc");
// assert(as_string(*out) == "abc");
// ```
as_string :: (out: *Out) -> string {
    return cast(string) bytes(out);
}

// Escapes ampersands and angle brackets, copying safe runs together.
// ```jai
// out: Out;
// defer free(*out);
// escape_text(*out, "<&>");
// assert(as_string(*out) == "&lt;&amp;&gt;");
// ```
escape_text :: (out: *Out, s: string) {
    escape(out, s, false);
}

// Escapes quoted attributes, including both quote styles.
// ```jai
// out: Out;
// defer free(*out);
// escape_attribute(*out, "\"'");
// assert(as_string(*out) == "&quot;&#39;");
// ```
escape_attribute :: (out: *Out, s: string) {
    escape(out, s, true);
}

// Compiles a constant template in the caller's scope. The first argument must be an
// identifier or `*identifier`; its name need not be `out`. Components start with uppercase.
// Control branches must finish in the same HTML state; loops preserve their entry state.
// ```jai
// Card :: (dest: *Out, title: string) {
//     html(dest, "<p>{title}</p>");
// }
// out: Out;
// defer free(*out);
// html(*out, "<main>{Card(\"Hi\")}</main>");
// assert(as_string(*out) == "<main><p>Hi</p></main>");
// ```
html :: (destination: *Out, $t: string, loc := #caller_code) #expand {
    #insert,scope(loc) #run compile_template(t, loc);
}

#assert OS != .WASM "Extensions/Web writes pages from worker threads, and WebAssembly has none";

#load "template.jai";
#load "writer.jai";
#load "parallel.jai";
#load "assets.jai";

#scope_module
#import "Basic";
B :: #import "Basic";
#import "String";
#import "Compiler";
Arena :: #import "Pool";
Literal :: #import "Extensions/String_Literal";

escape :: (out: *Out, s: string, attribute: bool) {
    start := 0;

    for c, i: s {
        replacement := "";
        if c == #char "&" replacement = "&amp;";
        else if c == #char "<" replacement = "&lt;";
        else if c == #char ">" replacement = "&gt;";
        else if attribute && c == #char "\"" replacement = "&quot;";
        else if attribute && c == #char "'" replacement = "&#39;";
        if replacement.count == 0 continue;

        append(out, slice(s, start, i - start));
        append(out, replacement);
        start = i + 1;
    }

    append(out, slice(s, start, s.count - start));
}

save :: (pool: *Arena.Pool, s: string) -> string {
    result := string.{ s.count, cast(*u8) Arena.get(pool, s.count) };
    memcpy(result.data, s.data, s.count);
    return result;
}

// Where the link strings of one page live; offsets stay valid when the byte array grows.
Link_Recorder :: struct {
    bytes: [..] u8;
    start: int;
    offsets: [..] Link_Offset;
    url_start: int; // where the URL attribute being written began in the page
    url_holed: bool; // a value that is not `Html` went into it
}

// Offsets remain valid when the owning byte array grows; links are rebased after growth.
Link_Offset :: struct {
    start: int;
    count: int;
}
