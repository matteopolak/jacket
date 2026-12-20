// Ours: the highlighter colours Jai source with the current theme's code roles.
#import "Basic";
#import "Extensions/Testing";

// The colour of the span that starts at `from`, or a transparent colour when no span does.
span_color :: (spans: [] Highlight_Span, from: int) -> Color {
    for spans if it.start == from return it.color;
    return .{};
}

highlight_line :: (line: string) -> [..] Highlight_Span {
    spans: [..] Highlight_Span;
    spans.allocator = temp;
    highlight_jai(line, 0, null, *spans);

    return spans;
}

spans_take_their_colours_from_the_theme_roles :: (t: *Test) {
    ui := headless(.{ width = 100, height = 100 });

    defer free(*ui);

    custom := editor_theme();

    custom.syntax_keyword = rgb(1, 0, 0);
    custom.syntax_type = rgb(2, 0, 0);
    custom.syntax_function = rgb(3, 0, 0);
    custom.syntax_variable = rgb(4, 0, 0);
    custom.syntax_constant = rgb(5, 0, 0);
    custom.syntax_number = rgb(6, 0, 0);
    custom.syntax_string = rgb(7, 0, 0);
    custom.syntax_comment = rgb(8, 0, 0);
    custom.syntax_directive = rgb(9, 0, 0);
    custom.syntax_operator = rgb(10, 0, 0);
    custom.syntax_punctuation = rgb(11, 0, 0);
    custom.syntax_decorator = rgb(12, 0, 0);
    set_theme(*ui, custom);

    push_ui(*ui);
    defer pop_ui();

    //          0         1         2         3
    //          0123456789012345678901234567890123
    spans := highlight_line("if x == 42 { return \"s\"; } // c");

    expect_equal(span_color(spans, 0), custom.syntax_keyword); // if
    expect_equal(span_color(spans, 3), custom.syntax_variable); // x
    expect_equal(span_color(spans, 5), custom.syntax_operator); // ==
    expect_equal(span_color(spans, 8), custom.syntax_number); // 42
    expect_equal(span_color(spans, 11), custom.syntax_punctuation); // {
    expect_equal(span_color(spans, 13), custom.syntax_keyword); // return
    expect_equal(span_color(spans, 20), custom.syntax_string); // "s"
    expect_equal(span_color(spans, 27), custom.syntax_comment); // // c

    spans = highlight_line("#import \"Basic\";");
    expect_equal(span_color(spans, 0), custom.syntax_directive);

    spans = highlight_line("Vector :: struct { x: float; }");
    expect_equal(span_color(spans, 0), custom.syntax_type); // a name declared as a struct
    expect_equal(span_color(spans, 10), custom.syntax_keyword); // struct
    expect_equal(span_color(spans, 22), custom.syntax_type); // float

    spans = highlight_line("area :: (v: Vector) -> float {");
    expect_equal(span_color(spans, 0), custom.syntax_function); // a name declared as a procedure

    spans = highlight_line("LIMIT :: 10;");
    expect_equal(span_color(spans, 0), custom.syntax_constant);
    expect_equal(span_color(spans, 9), custom.syntax_number);

    spans = highlight_line("x := null;");
    expect_equal(span_color(spans, 5), custom.syntax_constant); // null

    spans = highlight_line("count: int @note");
    expect_equal(span_color(spans, 11), custom.syntax_decorator);
} @test

a_theme_change_recolours_the_same_line :: (t: *Test) {
    ui := headless(.{ width = 100, height = 100 });

    defer free(*ui);

    push_ui(*ui);
    defer pop_ui();

    mocha_theme, _ := bundled_theme("catppuccin-mocha");
    latte_theme, _ := bundled_theme("catppuccin-latte");

    set_theme(mocha_theme);
    mocha := span_color(highlight_line("return"), 0);

    set_theme(latte_theme);
    latte := span_color(highlight_line("return"), 0);

    expect(mocha.a > 0 && latte.a > 0);
    expect(mocha != latte);
} @test
