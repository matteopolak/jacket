//! A procedure whose signature does not check keeps that error when it is only passed to a
//! polymorphic procedure.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use test_support::compiler::compile_virtual;

#[test]
fn the_signature_error_is_the_one_reported() {
    // The bodies reject anything but a procedure type, so a made-up type shows.
    let body = "{ #assert type_info(H).type == .PROCEDURE; }";
    let calls = [
        ("get :: ($handler: $H) BODY", "get(h);"),
        ("get :: (handler: $H) BODY", "get(h);"),
        // Among overloads, it is not a mismatch with each of them.
        (
            "A :: struct {} B :: struct {}\nget :: (a: A, handler: $H) BODY\nget :: (b: B, handler: $H) BODY",
            "a: A; get(a, h);",
        ),
    ];

    for (declarations, call) in calls {
        // `h` is local, so only the call makes the compiler look at its signature.
        let declarations = declarations.replace("BODY", body);
        let main = format!("{declarations}\nmain :: () {{ h :: (id: Nope) {{ }} {call} }}");
        let (_, result) = compile_virtual(&[("/main.jai", &main)], "/main.jai", |_| {});
        let message = result.expect_err(&main).message.clone();

        assert_eq!(message, "unknown identifier `Nope`", "{main}");
    }
}
