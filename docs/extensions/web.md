# Web

`Extensions/Web` builds static sites from Jai. It provides HTML templates compiled at compile time, components as plain procedures, a parallel page writer and a link check. `jacket doc`'s theme is written with it. It is experimental and native only, since it uses threads and files.

```jai
#import "Extensions/Web";

Card :: (out: *Out, title: string, href: string) {
    html(out, #string HTML
<a class="card" href="{href}"><h2>{title}</h2></a>
HTML
    );
}

Page :: (out: *Out, cards: [] string) {
    html(out, #string HTML
<main>{for cards}{Card(it, "/")}{end}</main>
HTML
    );
}

w: Site_Writer;

init(*w, "site", "/");
out: Out;
Page(*out, .["A & B"]);
write_page(*w, "", *out);           // site/index.html
problems := check_links(*w);        // links to pages or files that weren't written
```

The module depends on `Basic`, `Pool`, `Thread`, `File`, `Sort`, `Extensions/Hash_Map` and `Extensions/String_Literal`.

## Templates

`html(out, $t)` is a macro. It parses the constant template once with `#run compile_template` and inserts plain append calls in the caller's scope, so holes see the caller's locals. Literal bytes are copied as written. Mistakes are compile errors that point at the byte in the template (through `Extensions/String_Literal`).

### Holes

- `{expr}` is escaped for where it sits, text or quoted attribute. Strings, integers and floats are accepted; `bool` and structs are compile errors.
- An `Html` value (`cast(Html) s`) is inserted raw. Use it for markup you made or checked yourself.
- Inside `<script>` and `<style>` only `Html` holes are allowed.
- `{Name(args)}`, with an uppercase first letter, calls a component with `out` passed first. Components are ordinary procedures, so overloads work as slots: a polymorphic layout calls `{Main(page)}` and each page type supplies its own `Main`.
- `{if c}`, `{else if c}`, `{else}`, `{for xs}` (with `it` and `it_index`) and `{end}` control the output. Branches must end in the same HTML state: in text, in a tag, or in an attribute.

## Writing pages

`Out` is a growable byte buffer. `as_string(*out)` and `bytes(*out)` borrow its contents till the next append, and `free(*out)` releases it. Each `href` and `src` value is recorded as a link while the page is written, unless `record_links = false`. `reset` keeps the capacity, so one `Out` per thread serves every page.

`write_page(w, "api/x", out)` writes `api/x.html` and keeps its links; the empty path writes `index.html`. `write_file` writes any other file. Both are thread safe and report failures only by adding to `w.errors`.

`init(*w, dir, base, dry_run = true)` writes nothing but still records paths and links, which is how `jacket doc --check` works.

`render_parallel(jobs, render, data)` runs `render(out, *job, data)` on a `Thread_Group`. Each worker reuses one `Out`, and temporary storage is reset after each job.

## Checking links

`check_links(*w)` reports internal links that point at nothing written, and links ending in `.html` or `/`; the list is in temporary storage. `check_links(*w, .SHAPE)` skips the existence check. A link resolves to the file, or to the file plus `.html`; `#fragment` and `?query` parts are ignored. Links inside `Html` holes count too, because the whole page is scanned when it is written.

## Assets

`content_stamp(bytes)` returns 8 hex digits, the top half of FNV-1a 64, for `?v=` cache busting. `compact_css` and `compact_js` drop comments and blank or edge whitespace. They do not minify.

## Changing it

- Template parsing and the generated code are in `template.jai`; the generated code calls `compile_template` and `Template.*`. The HTML states are the `Mode` enum, and a new hole context needs a mode and an escape rule.
- New compile errors get a case in `tests/negative/` with its `//= stderr` section.
- Every public declaration needs a doc comment with an example. `jacket test stdlib/Extensions/Web` runs them and `tests/suite.jai`.
