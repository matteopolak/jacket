#import "Basic";

Style :: enum {
    PLAIN;
    FANCY;
}

render :: (style := Style.PLAIN) -> string {
    return ifx style == .FANCY then "fancy" else "plain";
}

fancy :: #bake_arguments render(style = .FANCY);

main :: () {
    assert(fancy() == "fancy", "a baked argument without a declared type takes the type of its default");
    print("ok\n");
}
// Cites: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 5:02:35], [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:56:53]
