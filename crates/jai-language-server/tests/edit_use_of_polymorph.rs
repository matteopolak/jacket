//! A polymorphic procedure used without arguments is the user's error: it goes with the body
//! that wrote it, and the kept compile's spans still move to the text.
use crate::in_place::in_place;

const MAIN: &str = "#import \"Basic\";\n\
    other :: () -> s64 {\n    return 7;\n}\n\
    main :: () {\n    x := other();\n    print(\"%\\n\", x);\n}\n";

#[test]
fn a_polymorph_named_in_a_body_is_forgotten_with_the_body() {
    let named = MAIN.replace("x := other();", "x := New;");

    in_place(
        "polymorph-named-in-body",
        MAIN,
        &[named.clone(), MAIN.to_owned(), named, MAIN.to_owned()],
    );
}
