//! An error in the text of a string `#insert` names the `#insert` that produced it.
use test_support::compiler::compile_virtual;

#[test]
fn an_error_in_inserted_text_names_the_line_and_column_of_the_insert() {
    let (compiler, result) = compile_virtual(
        &[(
            "/main.jai",
            "main :: () {\n    first := 1;\n    #insert \"value : int = ;\";\n}\n",
        )],
        "/main.jai",
        |_| {},
    );
    let error = compiler.render(&result.expect_err("the inserted text does not parse"));

    assert!(
        error.contains("/main.jai:3:13: note: this text is produced by the `#insert` here"),
        "{error}"
    );
}
