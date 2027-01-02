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

`html(out, template)` is a macro that parses a constant template at compile time and inserts plain appends into your procedure, so the holes in it see your local variables. Text outside the holes is copied as written, and a mistake in the template is a compile error that points at the byte.

| In a template | What it does |
| --- | --- |
| `{expr}` | writes the value, escaped for where it sits |
| `{Name(args)}` | calls the component `Name` with `out` first; the capital letter marks it |
| `{if c}`, `{else if c}`, `{else}`, `{end}` | conditional output |
| `{for xs}`, `{end}` | a loop, with `it` and `it_index` |

Components are ordinary procedures, so overloading works as a slot: a polymorphic layout can call `{Main(page)}` and each page type supplies its own. The branches of an `if` must all end in the same place in the HTML, whether that is text, a tag or an attribute.

## Escaping

A `{expr}` hole in text or in a quoted attribute takes strings, integers and floats. A `bool` or a struct is a compile error. To insert markup you made or checked yourself, cast it: `cast(Html) s` goes in raw, and it is the only kind of value allowed inside `<script>` and `<style>`.

Some attributes are interpreted again after the browser has decoded them, so they take numbers and `Html` and never a string. These are the event handlers (`onclick="…"`), `style`, `srcdoc`, the `content` of a `<meta http-equiv>`, and `to`, `from`, `by` and `values` of an SVG `<set>` or `<animate>`. An `Html` value in `srcdoc` is escaped for the attribute, so the frame gets exactly that markup.

A hole in an attribute that holds a URL, such as `href`, `src` or `action`, is also checked when the page is written. A value that would make a `javascript:`, `vbscript:` or `data:` URL is replaced by `about:invalid` and logged. `data:` URLs of pictures other than SVG, sound, video and fonts are allowed, and so is any `Html` value.

## Writing pages

`Out` is a growable byte buffer. `as_string` and `bytes` borrow its contents until the next append, `reset` empties it and keeps the capacity, and `free` releases it, so one `Out` per thread serves every page.

`write_page(w, "api/x", out)` writes `api/x.html`, the empty path being `index.html`, and `write_file` writes any other file. Both are safe to call from several threads and record failures in `w.errors`. `render_parallel(jobs, render, data)` calls `render(out, *job, data)` for each job on a thread group, reusing one `Out` per worker and resetting temporary storage after each job. With `init(*w, dir, base, dry_run = true)` nothing is written, but paths and links are still recorded, which is how `jacket doc --check` works.

## Checking links

Every `href` and `src` is recorded as pages are written, including those inside `Html` values, unless the `Out` has `record_links = false`. `check_links(*w)` returns, in temporary storage, the internal links that lead to no written file and those that end in `.html` or `/`. A link may name a file with or without its `.html`, `#fragment` and `?query` are ignored, and a relative link starts from its page's folder. Links with a scheme, such as `mailto:`, and links starting with `//` leave the site and aren't checked. `check_links(*w, .SHAPE)` checks only the form of each link, not whether the target exists.

`content_stamp(bytes)` returns 8 hex digits for `?v=` cache busting. `compact_css` and `compact_js` remove comments and blank lines and trim line edges, without minifying further.
