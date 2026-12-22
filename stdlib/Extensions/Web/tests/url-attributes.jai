// Ours: a value in a URL attribute cannot make a URL that runs script.
// test: only(.LINUX, .MACOS, .WINDOWS)

#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Web";

render_link :: (url: string) -> (string, [] string) {
    out: Out;
    html(*out, "<a href=\"{url}\">x</a>");
    return as_string(*out), out.links;
}

#run {
    for string.[
        "javascript:alert(1)", "JaVaScRiPt:alert(1)", "  \x01javascript:alert(1)", "java\tscr\nipt:alert(1)",
        "vbscript:x", "data:text/html,<script>", "DATA:image/svg+xml,<svg>",
        "data:image/s\tvg+xml,<svg>", "data:ima\nge/svg+xml,<svg>",
    ] {
        page, links := render_link(it);
        assert(page == "<a href=\"about:invalid\">x</a>", "% gave %", it, page);
        assert(links.count == 1 && links[0] == "about:invalid");
    }

    for string.[
        "https://example.com/?q=javascript:1", "/a:b", "javascript/x", "mailto:a@b.c", "data:image/png;base64,AA==", "#top", "",
    ] {
        page, links := render_link(it);
        assert(page != "<a href=\"about:invalid\">x</a>", "% was refused", it);
    }

    // A literal prefix in the template does not let a hole finish the scheme.
    rest := "script:alert(1)";
    out: Out;

    html(*out, "<form action=\"java{rest}\"></form><img src=\"javascript:void\" alt=\"{rest}\">");
    assert(as_string(*out) == "<form action=\"about:invalid\"></form><img src=\"javascript:void\" alt=\"script:alert(1)\">", as_string(*out));

    // `Html` is the caller's word.
    trusted := cast(Html) "javascript:go()";
    safe: Out;

    {
        out := *safe;
        html(out, "<a href=\"{trusted}\">x</a>");
    }

    assert(as_string(*safe) == "<a href=\"javascript:go()\">x</a>", as_string(*safe));
}

main :: () {}
