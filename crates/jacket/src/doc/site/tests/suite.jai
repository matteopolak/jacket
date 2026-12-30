#load "../theme.jai";
#import "Extensions/Testing";

fixture :: ($T: Type, name: string) -> T {
    text, ok := F.read_entire_file(tprint("%fixtures/%.json", #filepath, name));

    assert(ok);
    defer free(text);
    value, error := from_json(T, text);

    assert(error.kind == .NONE, error_text(error));

    return value;
}

render :: (site: *Site_View, view: *Page_View, module: *Module_View = null) -> string {
    out: Out;
    defer free(*out);
    Render(*out, site, view, module);
    return copy_string(as_string(*out));
}

the_experimental_badge_is_beside_what_is_tagged :: () {
    site := fixture(Site_View, "site");
    moving := fixture(Module_View, "moving");
    steady := fixture(Module_View, "steady");

    defer {
        free_json(*site);
        free_json(*moving);
        free_json(*steady);
    }

    // main.jai stamps asset URLs; the fixture has none.
    site.categories_url = copy_string("/assets/categories.css?v=00000000");
    a := render(*site, *moving.page, *moving);
    b := render(*site, *steady.page, *steady);
    tagged := render(*site, *moving.items[0], *moving);
    inherited := render(*site, *moving.items[1], *moving);
    untagged := render(*site, *steady.items[1], *steady);

    defer {
        free(a);
        free(b);
        free(tagged);
        free(inherited);
        free(untagged);
    }

    expect(contains(a, "<span class=\"badge exp\""));
    expect(!contains(b, "<span class=\"badge exp\""));
    expect(contains(tagged, "<span class=\"badge exp\""));
    expect(contains(inherited, "badge exp"));
    expect(!contains(untagged, "badge exp"));
} @test

a_category_badge_marks_its_modules_and_their_items :: () {
    site := fixture(Site_View, "site");
    moving := fixture(Module_View, "moving");
    steady := fixture(Module_View, "steady");

    defer {
        free_json(*site);
        free_json(*moving);
        free_json(*steady);
    }

    // main.jai stamps asset URLs; the fixture has none.
    site.categories_url = copy_string("/assets/categories.css?v=00000000");
    a := render(*site, *moving.page, *moving);
    item := render(*site, *moving.items[1], *moving);
    b := render(*site, *steady.page, *steady);
    home := render(*site, *site.index);

    defer {
        free(a);
        free(item);
        free(b);
        free(home);
    }

    badge := "<span class=\"badge cat-1\" title=\"Not part of the library\">extension</span>";

    expect(contains(a, badge));
    expect(contains(item, badge));
    expect(!contains(b, badge));
    expect(contains(home, "<link rel=\"stylesheet\" href=\"/assets/categories.css?v=00000000\">"));
    colors: Out;

    defer free(*colors);
    CategoryStyle(*colors, *site);
    expect(contains(as_string(*colors), ".cat-1{--c:#1f7a8c}"));
} @test

lists_mark_experimental_modules_and_items :: () {
    site := fixture(Site_View, "site");
    steady := fixture(Module_View, "steady");

    defer {
        free_json(*site);
        free_json(*steady);
    }

    list := render(*site, *steady.page, *steady);

    defer free(list);
    first := find_index_from_left(list, "class=\"badge exp sm\"");

    expect(first >= 0);
    expect(find_index_from_left(list, "class=\"badge exp sm\"", first + 1) < 0);
    expect(contains(list, "Moving<span class=\"dot exp\""));
    expect(contains(list, "<li class=\"pf full\""));
} @test

foreign_declarations_follow_the_own_items_and_have_pages :: () {
    site := fixture(Site_View, "site");
    vendor := fixture(Module_View, "vendor");

    defer {
        free_json(*site);
        free_json(*vendor);
    }

    page := render(*site, *vendor.page, *vendor);

    defer free(page);
    own := find_index_from_left(page, "id=\"own\"");
    max := find_index_from_left(page, "id=\"MAX\"");

    expect(own >= 0 && max > own);
    expect(contains(advance(page, max), "class=\"badge sm foreign\""));
    expect(contains(page, "FAST"));
    expect(contains(page, "href=\"/api/Vendor/MAX\""));
} @test

generated_items_are_tagged_on_rows_pages_and_neighbours :: () {
    site := fixture(Site_View, "site");
    made := fixture(Module_View, "generated");

    defer {
        free_json(*site);
        free_json(*made);
    }

    page := render(*site, *made.page, *made);

    defer free(page);
    own := find_index_from_left(page, "id=\"own\"");
    max := find_index_from_left(page, "id=\"MAX\"");

    expect(own >= 0 && max > own);
    // Only the row of `own` carries the tag.
    expect(contains(advance(page, own), "class=\"badge sm generated\""));
    expect(find_index_from_left(advance(page, max), "class=\"badge sm generated\"") < 0);
    item := render(*site, *made.items[0], *made);

    defer free(item);
    expect(contains(item, "<span class=\"badge generated\""));
    expect(contains(item, "moving<span class=\"dot generated\""));
    other := render(*site, *made.items[1], *made);

    defer free(other);
    expect(!contains(other, "<span class=\"badge generated\""));
} @test

module_parameters_have_a_section_before_the_items :: () {
    site := fixture(Site_View, "site");
    steady := fixture(Module_View, "steady");
    moving := fixture(Module_View, "moving");

    defer {
        free_json(*site);
        free_json(*steady);
        free_json(*moving);
    }

    page := render(*site, *steady.page, *steady);
    other := render(*site, *moving.page, *moving);

    defer {
        free(page);
        free(other);
    }

    at := find_index_from_left(page, "id=\"parameters\"");

    expect(at >= 0 && at < find_index_from_left(page, "id=\"constants\""));
    expect(contains(page, "<span class=\"pname\">STRICT</span><span class=\"colon\">: </span><span class=\"ty\">bool</span><span class=\"colon\"> = </span><span class=\"k\">false</span>"));
    expect(contains(page, "Checks more."));
    expect(contains(page, "href=\"#parameters\""));
    expect(!contains(other, "Module parameters"));
} @test

examples_and_legacy_escaping :: () {
    out: Out;

    defer free(*out);
    note := "Can't run \"x\" & y";
    e := Example.{ code_html = "<b>x</b>", note = *note };

    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "disabled title=\"Can't run &quot;x&quot; &amp; y\""));
    expect(!contains(as_string(*out), "ex-note"));
    expect(!contains(as_string(*out), "class=\"ed\""));
    reset(*out);
    id := "abc";

    e.id = *id;
    e.compact = true;
    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "ex compact"));
    expect(contains(as_string(*out), "data-act=\"reset\""));
    expect(contains(as_string(*out), "<div class=\"ex-tools\">"));
    expect(contains(as_string(*out), "data-program=\"abc\""));
    expect(contains(as_string(*out), "<div class=\"ed\"><pre class=\"code\"><code><b>x</b></code></pre></div>"));
    reset(*out);
    e.compact = false;
    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "<div class=\"ed\"><pre class=\"code\"><code><b>x</b></code></pre></div>"));
    reset(*out);
    e.gutter = "1\n2";
    e.marks = "[[0,1,0,2,1,\"x\"]]";
    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "<figure class=\"ex\" data-marks=\"[[0,1,0,2,1,&quot;x&quot;]]\">"));
    expect(contains(as_string(*out), "<div class=\"ed num\"><div class=\"gut\" aria-hidden=\"true\">1\n2</div><pre class=\"code col\">"));
    reset(*out);
    e.plain = true;
    ExampleBlock(*out, *e);
    expect_equal(as_string(*out), "<figure class=\"ex plain\"><pre class=\"code\"><code><b>x</b></code></pre></figure>");
} @test

a_range_of_a_program_shows_where_it_starts_and_how_much_more_there_is :: () {
    out: Out;

    defer free(*out);
    id := "abc";
    e := Example.{ code_html = "x", id = *id, gutter = "74", first = 74, above = 73, below = 20 };

    ExampleBlock(*out, *e);
    html := as_string(*out);

    expect(contains(html, "<figure class=\"ex\" data-first=\"74\">"));
    expect(contains(html, "<button type=\"button\" class=\"ex-more js-only\" data-act=\"more-up\" aria-label=\"Show more of the program above\">73 more above</button><div class=\"ed num\">"));
    expect(contains(html, "</pre></div><button type=\"button\" class=\"ex-more js-only\" data-act=\"more-down\" aria-label=\"Show more of the program below\">20 more below</button>"));
    reset(*out);
    // At the end of the program there is nothing below to show.
    e.below = 0;
    ExampleBlock(*out, *e);
    expect(!contains(as_string(*out), "more-down"));
} @test

an_example_shows_what_the_build_printed_until_the_reader_runs_it :: () {
    out: Out;

    defer free(*out);
    id := "abc";
    e := Example.{ code_html = "x", id = *id };

    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "<div class=\"ex-out\" role=\"status\" hidden></div>"));
    reset(*out);
    e.output_label = "Ran";
    e.output_html = "1 &lt; 2";
    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "<div class=\"ex-out\" role=\"status\"><span class=\"ex-st\" role=\"img\" aria-label=\"Ran\" title=\"Ran\"></span><pre>1 &lt; 2</pre></div>"));
    reset(*out);
    e.output_label = "Ran";
    e.output_html = "";
    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "<span class=\"ex-st\" role=\"img\" aria-label=\"Ran\" title=\"Ran\"></span><span class=\"ex-none\">No output</span></div>"));
    expect(!contains(as_string(*out), "<pre></pre>"));
    reset(*out);
    e.output_label = "Failed";
    e.output_html = "<span class=\"de\">error</span>";
    e.output_failed = true;
    ExampleBlock(*out, *e);
    expect(contains(as_string(*out), "<div class=\"ex-out bad\" role=\"status\"><span class=\"ex-st\" role=\"img\" aria-label=\"Failed\" title=\"Failed\"></span><pre><span class=\"de\">error</span></pre></div>"));
    expect(!contains(as_string(*out), "ex-title"));
} @test

sidebar_windows_and_toc :: () {
    site := fixture(Site_View, "site");
    moving := fixture(Module_View, "moving");

    defer {
        free_json(*site);
        free_json(*moving);
    }

    side := get_pointer(*moving.items[1].sidebar, Sidebar_Item);
    side.start = 1;
    page := render(*site, *moving.items[1], *moving);

    defer free(page);
    expect(!contains(page, "href=\"/api/Extensions/Moving/moving\""));
    expect(contains(page, "href=\"/api/Extensions/Moving/steady\" aria-current=\"page\""));
    out: Out;

    defer free(*out);
    items := Outline_Item.[.{ id = "a", label = "A" }, .{ id = "b", label = "B" }];
    entry := variant(Outline, Outline_Items.{ items });

    OutlineEntry(*out, *entry);
    expect(contains(as_string(*out), "<li class=\"items\"><ul>"));
    expect(contains(as_string(*out), "<li><a href=\"#b\">B</a></li>"));
} @test

head_metadata_escapes_attributes_and_preserves_json :: () {
    site := fixture(Site_View, "site");
    view := fixture(Page_View, "head");

    defer {
        free_json(*site);
        free_json(*view);
    }

    out: Out;

    defer free(*out);
    HeadMeta(*out, *site, *view);
    text := as_string(*out);

    expect(contains(text, "<meta name=\"description\" content=\"A &lt;description&gt; &amp; &quot;quote&quot;\">"));
    expect(contains(text, "<meta property=\"og:title\" content=\"&lt;/script&gt;&quot;&amp;\">"));
    expect(contains(text, "<meta property=\"og:description\" content=\"A &lt;description&gt; &amp; &quot;quote&quot;\">"));
    expect(contains(text, "<meta property=\"og:site_name\" content=\"fixture &amp; &quot;docs&quot;\">"));
    expect(contains(text, "<meta property=\"og:type\" content=\"article&quot;&amp;\">"));
    expect(contains(text, "<meta property=\"og:url\" content=\"https://example.com/?a=1&amp;b=&quot;url&quot;\">"));
    expect(contains(text, "<meta property=\"og:image\" content=\"https://example.com/image?x=&quot;&amp;\">"));
    expect(contains(text, "<meta name=\"twitter:card\" content=\"summary_large_image&quot;&amp;\">"));
    expect(contains(text, "<link rel=\"canonical\" href=\"https://example.com/?a=1&amp;b=&quot;canonical&quot;\">"));
    expect(contains(text, "<meta name=\"robots\" content=\"noindex\">"));
    expect(contains(text, tprint("<script type=\"application/ld+json\">%</script>", view.head.json_ld)));
    expect(contains(text, "<\\/script>"));
    // The shell actually dispatches through HeadMeta too.
    page := render(*site, *view);

    defer free(page);
    expect(contains(page, text));
} @test

head_metadata_omits_unset_values :: () {
    site: Site_View;
    view: Page_View;
    out: Out;

    defer free(*out);
    HeadMeta(*out, *site, *view);
    expect_equal(as_string(*out), "");
    view.head.twitter_card = "summary";
    HeadMeta(*out, *site, *view);
    expect_equal(as_string(*out), "<meta name=\"twitter:card\" content=\"summary\">");
} @test

icons_put_the_fragment_after_the_stamp :: () {
    site := fixture(Site_View, "site");

    defer free_json(*site);
    site.icons_url = copy_string("/assets/icons.svg?v=12345678");
    site.repo = copy_string("https://example.com");
    page := render(*site, *site.index);

    defer free(page);

    for name: string.["search", "system", "chevron", "repo"] {
        expect(contains(page, tprint("href=\"/assets/icons.svg?v=12345678#%\"", name)));
    }

    expect(!contains(page, "assets/icons.svg#"));
} @test

shared_item_navigation_keeps_a_focused_fallback_window :: () {
    links: [12] Nav_Link;
    for *link, n: links {
        link.href = tprint("/api/Test/item%", n);
        link.label = tprint("item%", n);
    }

    groups := [] Nav_Link.[links];
    module: Module_View;
    module.page.path = "api/Test.html";
    module.nav = groups;
    writer: Site_Writer;

    init(*writer, "unused", "/", dry_run = true);
    defer free(*writer);
    nav_out: Out;

    defer free(*nav_out);
    stamps := WriteItemNav(*nav_out, *module, *writer);

    defer {
        for stamp: stamps free(stamp);
        free(stamps.data);
    }

    side := Sidebar_Item.{ start = 0, end = 12, current = 6 };
    out: Out;

    defer free(*out);
    ItemNavList(*out, *side, *module, stamps);
    expect(contains(as_string(*out), tprint("data-source=\"assets/nav/api/Test/0.html?v=%\"", stamps[0])));
    expect(contains(as_string(*out), "data-start=\"0\" data-end=\"12\" data-first=\"4\""));
    reset(*out);
    ItemNav(*out, *side, *module);
    text := as_string(*out);

    expect(!contains(text, ">item3<"));
    expect(contains(text, ">item4<"));
    expect(contains(text, "href=\"/api/Test/item6\" aria-current=\"page\""));
    expect(contains(text, ">item8<"));
    expect(!contains(text, ">item9<"));
    reset(*out);
    side.current = 0;
    ItemNav(*out, *side, *module);
    expect(contains(as_string(*out), ">item2<"));
    expect(!contains(as_string(*out), ">item3<"));
    reset(*out);
    side.start = 9;
    side.current = 11;
    ItemNavList(*out, *side, *module, stamps);
    expect(!contains(as_string(*out), "data-source"));
    ItemNav(*out, *side, *module);
    expect(contains(as_string(*out), ">item9<"));
    expect(contains(as_string(*out), "aria-current=\"page\">item11<"));
} @test

shared_navigation_urls_track_the_written_bytes :: () {
    links := NewArray(8, Nav_Link);

    defer array_free(links);

    defer {
        for link: links {
            free(link.href);
            free(link.label);
        }
    }

    for *link, n: links {
        link.href = sprint("/api/Test/item%", n);
        link.label = sprint("item%", n);
    }

    groups := [] Nav_Link.[links, links];
    module: Module_View;
    module.page.path = "api/Test.html";
    module.nav = groups;
    side := Sidebar_Item.{ start = 0, end = 8, current = 4 };
    writer: Site_Writer;

    init(*writer, "unused", "/", dry_run = true);
    changed_writer: Site_Writer;

    init(*changed_writer, "unused", "/", dry_run = true);

    defer {
        free(*writer);
        free(*changed_writer);
    }

    out: Out;

    defer free(*out);
    stamps := WriteItemNav(*out, *module, *writer);

    defer {
        for stamp: stamps free(stamp);
        free(stamps.data);
    }

    // Independently render the complete shared file, not just the inline window.
    for link: links NavLink(*out, *link);

    expect_equal(stamps[0], content_stamp(as_string(*out)));
    reset(*out);
    ItemNavList(*out, *side, *module, stamps);
    before := copy_string(as_string(*out));

    defer free(before);
    expect(contains(before, tprint("data-source=\"assets/nav/api/Test/0.html?v=%\"", stamps[0])));
    reset(*out);
    changed_links := array_copy(links);

    defer array_free(changed_links);
    // This row is outside the fallback, but changing it must still change the URL.
    changed_links[0].label = "renamed";
    groups[0] = changed_links;
    changed := WriteItemNav(*out, *module, *changed_writer);

    defer {
        for stamp: changed free(stamp);
        free(changed.data);
    }

    expect(stamps[0] != changed[0]);
    expect_equal(stamps[1], changed[1]);
    ItemNavList(*out, *side, *module, changed);
    after := as_string(*out);

    expect(contains(after, tprint("data-source=\"assets/nav/api/Test/0.html?v=%\"", changed[0])));
    expect(before != after);
    expect(writer.errors.count == 0 && changed_writer.errors.count == 0);
} @test

a_type_shows_its_declaration_on_its_row_and_page :: () {
    site := fixture(Site_View, "site");
    types := fixture(Module_View, "types");

    defer {
        free_json(*site);
        free_json(*types);
    }

    site.categories_url = copy_string("/assets/categories.css?v=00000000");
    list := render(*site, *types.page, *types);
    page := render(*site, *types.items[0], *types);

    defer {
        free(list);
        free(page);
    }

    expect(contains(list, "<div class=\"fold members\" data-fold=\"240\">\n<pre class=\"sig decl\"><code><span class=\"fn\">Queue</span> :: <span class=\"k\">struct</span>(T: Type) {"));
    expect(!contains(list, "class=\"sig-line\""));
    expect(contains(list, "<a href=\"/api/prelude/Allocator\">Allocator</a>"));
    declaration := find_index_from_left(page, "<section id=\"declaration\">");
    meta := find_index_from_left(page, "<div class=\"meta\">");

    expect(meta >= 0 && declaration > meta);
    // Fields are described in the declaration, so there is no table or outline entry for them.
    expect(!contains(page, "<section id=\"members\">"));
    expect(contains(page, "<span class=\"fc\" style=\"--i:4\">// Who waits, as <code>Waiter</code>.</span><span class=\"fl\" style=\"--i:4\" id=\"m-senders\">"));
    expect(contains(page, "<a href=\"/api/Types/Waiter\">Waiter</a>"));
    expect(contains(page, "<a href=\"#declaration\">Declaration</a>"));
    expect(!contains(page, "Not exported"));
} @test

a_type_the_module_does_not_export_has_a_page_with_no_neighbours :: () {
    site := fixture(Site_View, "site");
    types := fixture(Module_View, "types");

    defer {
        free_json(*site);
        free_json(*types);
    }

    site.categories_url = copy_string("/assets/categories.css?v=00000000");
    list := render(*site, *types.page, *types);
    page := render(*site, *types.items[1], *types);

    defer {
        free(list);
        free(page);
    }

    expect(!contains(list, "id=\"Waiter\""));
    title := find_index_from_left(page, "<h1 class=\"mono\">Waiter</h1>");
    note := find_index_from_left(page, "Not exported.");

    expect(title >= 0 && note > title && note < find_index_from_left(page, "<div class=\"meta\">"));
    expect(contains(page, "<section id=\"declaration\">"));
    expect(!contains(page, "nav-list mono"));
    expect(!contains(page, "<div class=\"nav-h\">Types</div>"));
    writer: Site_Writer;

    init(*writer, "unused", "/", dry_run = true);
    defer free(*writer);
    nav_out: Out;

    defer free(*nav_out);
    stamps := WriteItemNav(*nav_out, *types, *writer);

    defer {
        for stamp: stamps free(stamp);
        free(stamps.data);
    }

    expect(stamps.count == 2 && writer.errors.count == 0);
} @test

the_prelude_is_imported_by_every_program :: () {
    site := fixture(Site_View, "site");
    steady := fixture(Module_View, "steady");
    prelude := fixture(Module_View, "prelude");

    defer {
        free_json(*site);
        free_json(*steady);
        free_json(*prelude);
    }

    site.categories_url = copy_string("/assets/categories.css?v=00000000");
    other := render(*site, *steady.page, *steady);
    implicit := render(*site, *prelude.page, *prelude);

    defer {
        free(other);
        free(implicit);
    }

    expect(contains(other, "<span class=\"d\">#import</span> <span class=\"s\">\"Steady\"</span>;"));
    expect(!contains(implicit, "#import"));
    expect(contains(implicit, "Every program imports this module"));
} @test

search_has_an_explicit_accessible_name :: () {
    site := fixture(Site_View, "site");

    defer free_json(*site);
    out: Out;

    defer free(*out);
    Header(*out, *site);
    text := as_string(*out);

    expect(contains(text, "<label class=\"sr\" for=\"search-q\">Search the docs</label>"));
    expect(contains(text, "<input id=\"search-q\" type=\"search\""));
} @test

sidebar_initializers_precede_the_body_and_finish_after_navigation :: () {
    site := fixture(Site_View, "site");

    defer free_json(*site);
    site.early_js = copy_string("/*sidebar-state*/");
    page := render(*site, *site.index);

    defer free(page);
    state := find_index_from_left(page, "/*sidebar-state*/");
    head := find_index_from_left(page, "</head>");
    nav := find_index_from_left(page, "</nav></dialog>");
    ready := find_index_from_left(page, "<script>jacketSide()</script>");

    expect(state >= 0 && state < head && nav > head && ready > nav);
} @test

the_sidebar_is_one_dialog_that_the_header_button_opens :: () {
    site := fixture(Site_View, "site");

    defer free_json(*site);
    page := render(*site, *site.index);

    defer free(page);
    expect(contains(page, "id=\"modules-btn\""));
    expect(contains(page, "aria-controls=\"side\""));
    expect(contains(page, "<dialog class=\"side\" id=\"side\""));
    expect(!contains(page, "<details class=\"side\""));
} @test

the_playground_page_loads_its_own_assets_and_the_options_are_controls :: () {
    site := fixture(Site_View, "site");
    view := fixture(Page_View, "playground");

    defer {
        free_json(*site);
        free_json(*view);
    }

    site.playground_css_url = copy_string("/assets/playground.css?v=00000000");
    site.playground_script_url = copy_string("/assets/playground.js?v=00000000");
    page := render(*site, *view);

    defer free(page);
    expect(contains(page, "<div class=\"wrap wide\""));
    expect(contains(page, "<link rel=\"stylesheet\" href=\"/assets/playground.css?v=00000000\">"));
    expect(contains(page, "<script type=\"module\" src=\"/assets/playground.js?v=00000000\"></script>"));
    expect(contains(page, "data-runtime=\"/runtime.json\""));
    expect(contains(page, "<select id=\"pg-limit\" data-opt=\"limit\">"));
    expect(contains(page, "<select id=\"pg-indent\" data-opt=\"indent\">"));
    expect(contains(page, "data-act=\"run\""));
    expect(contains(page, "data-act=\"format\""));
    // Other pages keep the sidebar column.
    other := render(*site, *site.index);

    defer free(other);
    expect(!contains(other, "wrap wide"));
} @test

a_site_without_the_playground_says_how_to_add_it :: () {
    site := fixture(Site_View, "site");
    view := fixture(Page_View, "playground");

    defer {
        free_json(*site);
        free_json(*view);
    }

    content := get_pointer(*view.content, Content_Playground);
    content.ready = false;
    page := render(*site, *view);

    defer free(page);
    expect(contains(page, "built without the playground"));
    expect(contains(page, "<code>--no-playground</code>"));
    expect(!contains(page, "id=\"pg\""));
    expect(!contains(page, "playground.js"));
} @test

a_book_page_links_to_the_pages_beside_it :: () {
    site := fixture(Site_View, "site");
    view := fixture(Page_View, "guide");

    defer {
        free_json(*site);
        free_json(*view);
    }

    both := render(*site, *view);

    defer free(both);
    expect(contains(both, "<a class=\"pager-prev\" rel=\"prev\" href=\"/learn/control-flow\">&larr; Control &amp; flow</a>"));
    expect(contains(both, "<a class=\"pager-next\" rel=\"next\" href=\"/learn/structs\">"));
    expect(contains(both, "Structs &rarr;</a>"));

    // The first page has no previous link and the last has no next link.
    content := get_pointer(*view.content, Content_Guide);
    prev := content.prev;
    next := content.next;

    content.prev = null;
    first := render(*site, *view);

    defer free(first);
    expect(!contains(first, "pager-prev"));
    expect(contains(first, "pager-next"));
    content.prev = prev;
    content.next = null;
    last := render(*site, *view);

    defer free(last);
    expect(contains(last, "pager-prev"));
    expect(!contains(last, "pager-next"));
    content.prev = null;
    neither := render(*site, *view);

    defer free(neither);
    expect(!contains(neither, "class=\"pager\""));
    content.prev = prev;
    content.next = next;
} @test

the_header_marks_the_link_whose_section_is_open :: () {
    site := fixture(Site_View, "site");

    defer free_json(*site);
    links := Link.[
        .{ href = "/learn", label = "Learn" },
        .{ href = "/playground", label = "Playground" },
        .{ href = "https://example.com/learn", label = "Elsewhere" },
    ];
    cases := string.[
        "", "aria-current=\"page\">API<",
        "api/Basic/print.html", "aria-current=\"true\">API<",
        "learn.html", "aria-current=\"true\">Learn<",
        "learn/testing.html", "aria-current=\"true\">Learn<",
        "playground.html", "aria-current=\"true\">Playground<",
        "learning.html", "",
        "404.html", "",
    ];

    for base: string.["/", "/docs/"] {
        shown := site;

        shown.base = base;
        shown.header_links = links;
        shown.header_links[0].href = tprint("%learn", base);
        shown.header_links[1].href = tprint("%playground", base);

        for i: 0..cases.count / 2 - 1 {
            out: Out;

            defer free(*out);
            Header(*out, *shown, cases[2 * i]);
            header := as_string(*out);
            first := find_index_from_left(header, "aria-current");

            if !cases[2 * i + 1] {
                expect(first < 0);
                continue;
            }

            expect(contains(header, cases[2 * i + 1]));
            expect(first >= 0 && find_index_from_left(header, "aria-current", first + 1) < 0);
        }
    }
} @test

a_page_with_a_place_in_its_section_shows_a_breadcrumb_above_the_title :: () {
    site := fixture(Site_View, "site");
    view := fixture(Page_View, "guide");

    defer {
        free_json(*site);
        free_json(*view);
    }

    page := render(*site, *view);

    defer free(page);
    expect(contains(page, "<nav class=\"crumbs\" aria-label=\"Breadcrumb\"><ol class=\"crumb-list\"><li class=\"crumb\"><a class=\"crumb-link\" href=\"/learn\">Learn</a></li><li class=\"crumb\"><a class=\"crumb-link\" href=\"/learn#basics\">Basics</a></li><li class=\"crumb\"><span aria-current=\"page\">Procedures</span></li></ol></nav>"));

    // A page at the top of its section has none.
    content := get_pointer(*view.content, Content_Guide);
    crumbs := content.crumbs;

    content.crumbs.count = 0;
    top := render(*site, *view);

    defer free(top);
    expect(!contains(top, "Breadcrumb"));
    content.crumbs = crumbs;
} @test
