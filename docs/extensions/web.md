# Web

`Extensions/Web` builds static sites: HTML templates compiled at compile time, components as plain procedures, a parallel page writer and a link check. `jacket doc`'s theme is written with it. It's experimental and native only, since it uses threads and files.

```jai
#import "Basic";
#import "File";
#import "Extensions/Web";

Card :: (out: *Out, title: string, href: string) {
    html(out, #string HTML
<a class="card" href="{href}"><h2>{title}</h2></a>
HTML
    );
}

Page :: (out: *Out, titles: [] string) {
    html(out, #string HTML
<main>{for titles}{Card(it, "missing")}{end}</main>
HTML
    );
}

main :: () {
    w: Site_Writer;
    init(*w, "site", "/");

    out: Out;
    defer free(*out);
    Page(*out, .["A & B"]);
    write_page(*w, "", *out);                     // site/index.html

    content := read_entire_file("site/index.html");
    print("%", content);
    for check_links(*w)  print("%\n", it);
}
```

```text
<main><a class="card" href="missing"><h2>A &amp; B</h2></a>
</main>
index.html: link `missing` leads to no written file
```

## Templates

`html(out, $t)` is a macro that parses its constant template once with `#run compile_template` and inserts plain appends in the caller's scope, so holes see the caller's locals. Literal bytes are copied as written, and a mistake is a compile error pointing at the byte in the template (through [String_Literal](string-literal.md)).

A `{expr}` hole is escaped for where it sits, text or quoted attribute, taking strings, integers and floats, with `bool` and structs being compile errors. An `Html` value (`cast(Html) s`) is inserted raw, for markup you made or checked yourself, and it's the only kind of hole allowed inside `<script>` and `<style>`. Attributes the browser reads again after decoding them take numbers and `Html`, never a string: event handlers (`onclick="…"`), `style`, `srcdoc`, the `content` of a `<meta http-equiv>`, and `to`, `from`, `by` and `values` of an SVG `<set>` or `<animate>`. An `Html` value in `srcdoc` is escaped for the attribute, so the frame gets exactly that markup. `{Name(args)}` with a capital first letter calls a component with `out` first; components are ordinary procedures, so overloads work as slots, a polymorphic layout calling `{Main(page)}` and each page type supplying its own. `{if c}`, `{else if c}`, `{else}`, `{for xs}` (with `it` and `it_index`) and `{end}` control output, and branches must end in the same HTML state: text, tag or attribute.

A hole in an attribute that holds a URL (`href`, `src`, `action`, `formaction`, `data`, `poster`, `cite`, `background`, `ping`, `manifest`, `icon`, `codebase`, `xlink:href`) is also checked when the page is written. A value that would make a `javascript:`, `vbscript:` or `data:` URL is replaced by `about:invalid` and logged; `data:` pictures (not SVG), sound, video and fonts pass, as does an `Html` value.

## Writing pages

`Out` is a growable byte buffer that `as_string` and `bytes` borrow until the next append, `free` releases and `reset` empties keeping capacity, so one per thread serves every page. Each `href` and `src` is recorded as a link while writing, unless `record_links = false`. `write_page(w, "api/x", out)` writes `api/x.html` and keeps its links, the empty path being `index.html`, and `write_file` writes any other file; both are thread safe and report failures by adding to `w.errors`. `init(*w, dir, base, dry_run = true)` writes nothing but still records paths and links, which is how `jacket doc --check` works, and `render_parallel(jobs, render, data)` runs `render(out, *job, data)` on a `Thread_Group`, each worker reusing one `Out` and resetting temporary storage after each job.

`check_links(*w)` reports internal links to nothing written and links ending in `.html` or `/`, in temporary storage, a link resolving to the file or the file plus `.html` with `#fragment` and `?query` ignored, a relative one from its page's folder; a link with a scheme (`mailto:`) or starting with `//` leaves the site and isn't checked. `check_links(*w, .SHAPE)` skips the existence check. Links in `Html` holes count, since the whole page is scanned when written. `content_stamp(bytes)` is 8 hex digits, the top half of FNV-1a 64, for `?v=` cache busting, and `compact_css` and `compact_js` drop comments and blank or edge whitespace without minifying. The module depends on `Basic`, `Pool`, `Thread`, `File`, `Sort`, `Extensions/Hash_Map` and `Extensions/String_Literal`.
