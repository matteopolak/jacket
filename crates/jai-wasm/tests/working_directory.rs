//! Code runs in the main file's folder, as `jaic` runs it: a relative path of added code starts
//! there, whatever folder of the workspace the main file is in.
use std::collections::BTreeMap;

#[test]
fn an_added_string_loads_a_file_beside_the_main_file() {
    let files = BTreeMap::from([
        (
            "sub/main.jai".to_string(),
            br##"#import "Compiler";
#import "Basic";
#import "File";
#run {
    _, read := read_entire_file("beside.jai");
    assert(read, "compile-time code reads from the main file's folder");
}
#run {
    w := compiler_create_workspace("added");
    add_build_string("#load \"beside.jai\"; main :: () { beside(); }", w);
}
main :: () {}
"##
            .to_vec(),
        ),
        ("sub/beside.jai".to_string(), b"beside :: () {}\n".to_vec()),
    ]);
    let result = jai_wasm::play::run(&files, "sub/main.jai");

    assert_eq!(result.exit_code, Some(0), "{}", result.rendered);
    assert_eq!(result.failure_phase, None, "{}", result.stderr);
}
