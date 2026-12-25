// Concurrent output-tree metadata and collected errors. Use `init`, then `free` after all render
// threads join. Read errors and check_links only after the writes finish.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/docs/", dry_run = true);
// defer free(*w);
// write_file(*w, "site.css", "body {}");
// assert(w.errors.count == 0);
// ```
Site_Writer :: struct {
    out_dir: string;
    base_url: string;
    dry_run: bool;
    errors: [..] string;
    files: Maps.Map(string, [] string);
    folders: Maps.Map(string, bool);
    mutex: Threads.Mutex;
    pool: Arena.Pool;
}

// Prepares a writer for `out_dir`, where links resolve against `base_url`. A dry run retains paths
// and links, without retaining page bodies or touching the disk. The writer must not be copied
// after this.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/", true);
// defer free(*w);
// assert(w.dry_run);
// ```
init :: (w: *Site_Writer, out_dir: string, base_url: string, dry_run := false) {
    w.* = .{};
    w.out_dir = copy_string(out_dir);
    w.base_url = copy_string(base_url);
    w.dry_run = dry_run;
    Threads.init(*w.mutex);
}

// Releases metadata once all workers are finished.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/", true);
// free(*w);
// ```
free :: (w: *Site_Writer) {
    Maps.free(*w.files);
    Maps.free(*w.folders);
    array_free(w.errors);
    Arena.release(*w.pool);
    free(w.out_dir);
    free(w.base_url);
    Threads.destroy(*w.mutex);

    w.* = .{};
}

// Writes a page as `<path>.html` (the root page, with an empty path, as `index.html`) and copies
// its unescaped links into writer-owned storage. Paths are relative and have no trailing `/` or
// `.html`, so a page is served at its path without an extension; each page path has one producer.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/", true);
// defer free(*w);
// out: Out;
// defer free(*out);
// html(*out, "<p>Hi</p>");
// write_page(*w, "api", *out);
// assert(w.errors.count == 0);
// ```
write_page :: (w: *Site_Writer, path: string, out: *Out) {
    if ends_with(path, "/") || ends_with(path, ".html") {
        writer_error(w, "page path must have no trailing / or .html", path);
        return;
    }

    file := ifx path.count then tprint("%.html", path) else "index.html";
    // Trusted Html fragments may contain links too. Scan the complete page so a dry run
    // checks exactly the same attributes a written page contains.
    text := as_string(out);
    links: [..] string;
    links.allocator = temp;
    if out.record_links collect_page_links(text, *links);

    data := ifx w.dry_run then "" else text;

    write_output(w, file, data, links);
}

// Writes an asset, which also counts as a link target. A failure is added to `w.errors`.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/", true);
// defer free(*w);
// write_file(*w, "assets/a.js", "let a = 1;");
// assert(w.errors.count == 0);
// ```
write_file :: (w: *Site_Writer, path: string, data: string) {
    write_output(w, path, data, .[]);
}

// Writes a byte slice as an asset.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/", true);
// defer free(*w);
// data := u8.[1, 2, 3];
// write_file(*w, "data.bin", data);
// assert(w.errors.count == 0);
// ```
write_file :: (w: *Site_Writer, path: string, data: [] u8) {
    write_file(w, path, cast(string) data);
}

// How far [check_links] checks each internal link.
Link_Check :: enum u8 {
    RESOLVE; // a link must not end in `.html` or `/`, and must lead to a written page or file
    SHAPE; // only the shape of the link: it must not end in `.html` or `/`
}

// Reports sorted, unique internal-link problems with the API site's resolution rules. A link with
// a scheme (`https:`, `mailto:`) or starting with `//` leaves the site and isn't checked, and a
// relative link starts at its page's folder, as in a browser. The list
// and its strings are in temporary storage: print or copy them before the next reset.
// ```jai
// w: Site_Writer;
// init(*w, "unused", "/d/", true);
// defer free(*w);
// out: Out;
// defer free(*out);
// html(*out, "<a href=\"/d/\">home</a>");
// write_page(*w, "", *out);
// assert(check_links(*w).count == 0);
//
// html(*out, "<a href=\"/d/missing\">gone</a>");
// write_page(*w, "next", *out);
// assert(check_links(*w).count == 1);
// assert(check_links(*w, .SHAPE).count == 0);
// ```
check_links :: (w: *Site_Writer, check := Link_Check.RESOLVE) -> [] string {
    problems: [..] string;
    problems.allocator = temp;
    unique: Maps.Map(string, bool);

    defer Maps.free(*unique);

    using Maps;

    for links, path: w.files {
        if !ends_with(path, ".html") continue;

        for link: links {
            absolute := w.base_url.count > 0 && begins_with(link, w.base_url);
            if begins_with(link, "//") && !(absolute && begins_with(w.base_url, "//")) continue;

            inside := link;
            if absolute inside = advance(link, w.base_url.count);
            else if link.count == 0 || link[0] == #char "#" || link[0] == #char "?" || link[0] == #char "/" || has_scheme(link) continue;

            end := inside.count;

            for c, i: inside if c == #char "#" || c == #char "?" {
                end = i;
                break;
            }

            target := slice(inside, 0, end);
            message := "";

            if ends_with(target, ".html") message = tprint("%: link `%` ends in .html", path, link);
            else if ends_with(target, "/") message = tprint("%: link `%` ends in /", path, link);
            else if check == .RESOLVE {
                file := target;

                if !absolute {
                    inside_site: bool;
                    file, inside_site = from_folder_of(path, target);
                    if !inside_site continue;
                }

                if file.count == 0 file = "index.html";
                else if !Maps.find(*w.files, file) file = tprint("%.html", file);
                if !Maps.find(*w.files, file) message = tprint("%: link `%` leads to no written file", path, link);
            }

            if message.count && !Maps.find(*unique, message) {
                Maps.insert(*unique, message, true);
                array_add(*problems, message);
            }
        }
    }

    Sorting.quick_sort(problems, Sorting.compare_strings);

    return problems;
}

#scope_module
Maps :: #import "Extensions/Hash_Map";
Threads :: #import "Thread";
Files :: #import "File";
Sorting :: #import "Sort";

// `scheme:` before any `/`, `?` or `#`: a URL of its own, not a path in the site.
has_scheme :: (link: string) -> bool {
    for c, i: link {
        if c == #char ":" return i > 0;

        letter := (c | 32) >= #char "a" && (c | 32) <= #char "z";
        if letter continue;
        if i == 0 || !(c >= #char "0" && c <= #char "9" || c == #char "+" || c == #char "-" || c == #char ".") break;
    }

    return false;
}

// The path `link` names from the page at `page`, in temporary storage; false when `..` climbs out
// of the site.
from_folder_of :: (page: string, link: string) -> string, bool {
    parts: [..] string;
    parts.allocator = temp;
    slash := find_index_from_right(page, #char "/");

    if slash >= 0 {
        folders := split(slice(page, 0, slash), "/",, temp);
        for folders array_add(*parts, it);
    }

    names := split(link, "/",, temp);
    for names {
        if it == ".." {
            if parts.count == 0 return "", false;
            parts.count -= 1;
        } else if it != "." array_add(*parts, it);
    }

    return join(..parts, separator = "/",, temp), true;
}

writer_error :: (w: *Site_Writer, what: string, path: string) -> bool {
    Threads.lock(*w.mutex);
    defer Threads.unlock(*w.mutex);
    array_add(*w.errors, save(*w.pool, tprint("%: %", path, what)));
    return false;
}

safe_path :: (path: string) -> bool {
    if path.count == 0 || begins_with(path, "/") || contains(path, "\\") || contains(path, ":") return false;

    parts := split(path, "/");

    defer array_free(parts);
    for parts if it == ".." || it == "." return false;

    return true;
}

write_output :: (w: *Site_Writer, path: string, data: string, links: [] string) -> bool {
    if !safe_path(path) return writer_error(w, "invalid relative path", path);

    full := tprint("%/%", w.out_dir, path);
    directory := w.out_dir;
    slash := find_index_from_right(path, #char "/");

    if slash >= 0 directory = tprint("%/%", w.out_dir, slice(path, 0, slash));

    Threads.lock(*w.mutex);

    if !w.dry_run && !Maps.find(*w.folders, directory) {
        if !ensure_folder(w, directory) {
            array_add(*w.errors, save(*w.pool, tprint("%: cannot create folder", path)));
            Threads.unlock(*w.mutex);
            return false;
        }

    }

    Threads.unlock(*w.mutex);
    if !w.dry_run && !Files.write_entire_file(full, data) return writer_error(w, "cannot write file", path);

    Threads.lock(*w.mutex);
    defer Threads.unlock(*w.mutex);
    owned := cast(*string) Arena.get(*w.pool, links.count * size_of(string));
    for link, i: links owned[i] = save(*w.pool, link);

    Maps.insert(*w.files, save(*w.pool, path), .{ links.count, owned });

    return true;
}

// Called with the writer lock: sibling paths share cached ancestors.
ensure_folder :: (w: *Site_Writer, directory: string) -> bool {
    if Maps.find(*w.folders, directory) return true;

    if directory != w.out_dir {
        slash := find_index_from_right(directory, #char "/");
        if slash >= w.out_dir.count && !ensure_folder(w, slice(directory, 0, slash)) return false;
    }

    if !Files.make_directory_if_it_does_not_exist(directory, recursive = directory == w.out_dir) return false;

    Maps.insert(*w.folders, save(*w.pool, directory), true);

    return true;
}

// The `href` and `src` values of the page's tags, those of trusted fragments among them; HTML names are
// case-insensitive. Text, comments and what `script`, `style`, `textarea` and `title` hold are not tags.
collect_page_links :: (html: string, links: *[..] string) {
    i := 0;

    while i < html.count {
        if html[i] != #char "<" {
            i += 1;
            continue;
        }

        i += 1;

        if begins_with(slice(html, i, html.count - i), "!--") {
            end := find_index_from_left(html, "-->", i + 3);
            if end < 0 return;

            i = end + 3;
            continue;
        }

        if i >= html.count || !letter(html[i]) continue; // an end tag, a doctype or a stray `<`

        tag_start := i;

        while i < html.count && !html_space(html[i]) && html[i] != #char "/" && html[i] != #char ">" i += 1;

        tag := slice(html, tag_start, i - tag_start);

        while i < html.count && html[i] != #char ">" {
            if html_space(html[i]) || html[i] == #char "/" {
                i += 1;
                continue;
            }

            name_start := i;

            i += 1;

            while i < html.count && !html_space(html[i]) && html[i] != #char "/" && html[i] != #char ">" && html[i] != #char "=" i += 1;

            name := slice(html, name_start, i - name_start);

            while i < html.count && html_space(html[i]) i += 1;

            if i >= html.count || html[i] != #char "=" continue;

            i += 1;

            while i < html.count && html_space(html[i]) i += 1;

            if i >= html.count return;

            quote := html[i];

            if quote != #char "\"" && quote != #char "'" {
                while i < html.count && !html_space(html[i]) && html[i] != #char ">" i += 1;

                continue;
            }

            i += 1;
            end := find_index_from_left(html, quote, i);
            if end < 0 return;

            if equal_nocase(name, "href") || equal_nocase(name, "src") array_add(links, unescaped(slice(html, i, end - i)));

            i = end + 1;
        }

        for string.["script", "style", "textarea", "title"] {
            if !equal_nocase(tag, it) continue;

            while i < html.count {
                if html[i] == #char "<" && i + it.count + 1 < html.count && html[i + 1] == #char "/" && equal_nocase(slice(html, i + 2, it.count), it) break;

                i += 1;
            }

            break;
        }
    }
}

letter :: (c: u8) -> bool {
    return (c | 32) >= #char "a" && (c | 32) <= #char "z";
}

// The entities attribute escaping writes, as the characters they stand for. `&amp;` goes last, so what it
// yields is not read again.
unescaped :: (value: string) -> string {
    if !contains(value, "&") return value;

    result := value;

    names := string.["&#39;", "&quot;", "&lt;", "&gt;", "&amp;"];
    characters := string.["'", "\"", "<", ">", "&"];

    for names {
        replaced, _ := replace(result, it, characters[it_index]);

        result = copy_temporary_string(replaced);
        free(replaced);
    }

    return result;
}

html_space :: (c: u8) -> bool {
    return c == 32 || c == 9 || c == 10 || c == 13;
}
