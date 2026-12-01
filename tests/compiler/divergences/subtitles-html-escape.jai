// HTML output escapes `&`, `<`, `>` and `"` in the text; otherwise the result isn't valid HTML.

#import "Basic";
#import "Subtitles";

main :: () {
    text := "[1]\n:Sec\n=Bob\nTom & Jerry <b>\n"; // a line with & and <
    ok, subs := load_subtitles_from_memory(text, "t");

    assert(ok);
    sec := *subs.all_sections[0];
    sb: String_Builder;

    format_section_as_html(*sb, sec);
    html := builder_to_string(*sb);
    escaped := contains(html, "Tom &amp; Jerry &lt;b&gt;"); // escaped as entities

    print("%\n", html);
    print("contains \"Tom &amp; Jerry &lt;b&gt;\": % (want true)\n", escaped);
    assert(escaped);
    print("ok\n");
}

contains :: (s: string, sub: string) -> bool {
    for 0..s.count - sub.count {
        if slice(s, it, sub.count) == sub return true;
    }

    return false;
}

slice :: (s: string, i: int, n: int) -> string {
    r: string;
    r.data = s.data + i;
    r.count = n;
    return r;
}
