// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
#import "Basic";
G :: #import "GetRect";

Bits :: union {
    f: float64;
    u: u64;
}

main :: () {
    theme: G.Slider_Theme;
    state: G.Slider_State;
    ok, value := theme.parse_text_float("1.000000000000000166533453693773481063544750213623046875", *theme, *state);
    result: Bits;
    result.f = value;
    assert(ok && result.u == 0x3ff0000000000001, "UI parser must round rather than truncate significant digits");
    ok, value = theme.parse_text_float("4.9406564584124654417656879286822137236505980e-324", *theme, *state);
    result.f = value;
    assert(ok && result.u == 1, "UI parser must preserve a minimum subnormal");
    ok, value = theme.parse_text_float("-0", *theme, *state);
    result.f = value;
    assert(ok && result.u == 0x8000000000000000);
    ok, value = theme.parse_text_float(" 1.25 \t", *theme, *state);
    assert(ok && value == 1.25);
    ok, value = theme.parse_text_float("1.25 junk", *theme, *state);
    assert(!ok);
    theme.decimals = 20;
    formatted := theme.format_text_float("", "", 1.25, *theme, *state, .DISPLAY);

    defer free(formatted);
    assert(formatted == "1.25000000000000000000", "requested decimal precision must not be capped at twelve");
    print("canonical decimal precision ok\n");
}

// Cites: [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:55:44], [@danieltan1517/chess-jai, ui.jai:2110]
//= stdout
//| canonical decimal precision ok
//= exit 0
