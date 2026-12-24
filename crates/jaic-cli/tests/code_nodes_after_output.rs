//! `compiler_get_nodes` gives names and types however much the compile-time code did before it
//! asked: the code is not run again to make them.
use test_support::TempDir;

const PROGRAM: &str = r#"#import "Basic";
#import "Compiler";

show :: (code: Code) {
    root, expressions := compiler_get_nodes(code);
    for expressions if it.kind == .IDENT {
        ident := cast(*Code_Ident) it;
        print("% typed=% declared=%\n", ident.name, it.type != null, ident.resolved_declaration != null);
    }
}

x := 1;
counter := 0;

#run {
    counter += 1;
    print("run %\n", counter);
    show(#code x + 1);
    show(#code x + 2);
    for 1..2 show(compiler_get_code(compiler_get_nodes(#code x + 3)));
    print("run %\n", counter);
}

main :: () {}
"#;

#[test]
fn nodes_asked_for_after_output_have_names_and_types() {
    let dir = TempDir::new("cli-code-nodes-after-output");

    dir.write("nodes.jai", PROGRAM);
    let output = test_support::jaic!()
        .arg("nodes.jai")
        .arg("-check")
        .current_dir(dir.path())
        .output()
        .unwrap();
    let line = "x typed=true declared=true\n";

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("run 1\n{line}{line}{line}{line}run 1\n"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success());
}
