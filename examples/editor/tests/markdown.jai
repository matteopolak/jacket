// Ours: the Markdown the language server answers with becomes blocks and widgets.
#import "Basic";
#import "Extensions/Testing";

code_fences_rules_lists_and_paragraphs_become_blocks :: (t: *Test) {
    blocks := markdown_blocks("```jai\nf :: (a: int) -> int\n    return a;\n```\n\nFirst line\nsecond line.\n\n---\n\n- one `two`\n- three\n\n*expands to*");

    require(blocks.count == 6);
    expect(blocks[0].kind == .CODE && blocks[0].language == "jai" && blocks[0].text == "f :: (a: int) -> int\n    return a;");
    expect(blocks[1].kind == .PARAGRAPH && blocks[1].text == "First line second line.");
    expect(blocks[2].kind == .RULE);
    expect(blocks[3].kind == .ITEM && blocks[3].text == "one two");
    expect(blocks[4].kind == .ITEM && blocks[4].text == "three");
    expect(blocks[5].muted && blocks[5].text == "expands to");
} @test

a_longer_fence_holds_shorter_ones_and_escapes_keep_their_character :: (t: *Test) {
    blocks := markdown_blocks("````jai\ns := \"```\";\n````\n\n\\- not a list \\*here\\* \\_x\\_");

    require(blocks.count == 2);
    expect(blocks[0].text == "s := \"```\";");
    expect(blocks[1].kind == .PARAGRAPH && blocks[1].text == "- not a list *here* _x_");
} @test

code_is_drawn_in_the_editors_colours_and_text_wraps_in_the_popup_width :: (t: *Test) {
    ui := headless(.{ width = 600, height = 400, system_fonts = true });

    defer free(*ui);

    mount(*ui, *ui, (u: *UI_State) {
        for column(.{ padding = 8 }) {
            markdown("```jai\nf :: () -> int\n```\n\nWords that go on and on and on and on and on and on and on and on and on and on and on and on and on and on.", 200);
        }
    });
    frame(*ui);

    keyword := find_label(*ui, "int");

    require(keyword != null);
    push_ui(*ui);
    plain := theme().text;

    pop_ui();

    expect(keyword.text_style.color.r != plain.r || keyword.text_style.color.g != plain.g, "a code token has a colour from the highlighter");
    expect(find_label(*ui, "```jai") == null);

    wrapped := find_role(*ui, .TEXT, 1);

    require(wrapped != null);
    expect(wrapped.rect.w <= 200);
} @test
