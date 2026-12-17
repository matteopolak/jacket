//! A macro that declares a backtick name through an `#insert` Code value is not checked again
//! on its own when a call of it sits in the quoted code of another call.
use jai_language_server::{DiagnosticCode, DocumentUri, Session};
use test_support::lsp::{open_file, open_from_disk, project};

const MACRO: &str = "tag_of :: ($type: Type) -> group:=\"\", tag:=\"\" { return \"value\", \"tag\"; }\n\
\n\
arm :: (code: Code, call := #caller_code) #expand {\n\
    `_subject := #insert,scope(call) -> Code {\n\
        root := compiler_get_nodes(code);\n\
        if_root: *Code_If = xx root;\n\
        return compiler_get_code(if_root.condition);\n\
    };\n\
\n\
    group_name, tag_name :: #run tag_of(type_of(_subject));\n\
    #insert #run tprint(\"tags :: type_info(type_of(_subject.%));\", tag_name);\n\
    #insert #run tprint(\"groups :: type_info(type_of(_subject.%));\", group_name);\n\
\n\
    #insert,scope(call) -> Code {\n\
        if_root: *Code_If = xx compiler_get_nodes(code);\n\
        template :: #code _subject.tag_name;\n\
        condition, nodes := compiler_get_nodes(template);\n\
        for nodes if it.kind == .IDENT {\n\
            ident: *Code_Ident = xx it;\n\
            if ident.name == \"tag_name\" ident.name = tag_name;\n\
        }\n\
        if_root.condition = condition;\n\
        size := type_info(type_of(_subject)).runtime_size;\n\
        assert(size > 0);\n\
        assert(tags.names.count > 0);\n\
        assert(groups.runtime_size > 0);\n\
        return compiler_get_code(if_root);\n\
    }\n\
}\n\
\n\
#scope_file\n\
#import \"Basic\";\n\
#import \"Compiler\";\n";

const MODULE: &str = "#load \"arm.jai\";\n";

const MAIN: &str = "#import \"Basic\";\n\
using Arm :: #import,file \"module.jai\";\n\
\
main :: () {\n\
    Item :: struct {\n\
        tag: enum { ONE; TWO; };\n\
        value: s64;\n\
    }\n\
    Outer :: struct {\n\
        tag: enum { INNER; LEAF; };\n\
        value: s64;\n\
    }\n\
    item := Item.{tag = .ONE};\n\
    {\n\
        arm(#code if item == {\n\
            case .ONE; print(\"one\\n\");\n\
            case .TWO; print(\"two\\n\");\n\
        });\n\
    }\n\
    {\n\
        outer := Outer.{tag = .INNER};\n\
        arm(#code if outer == {\n\
            case .INNER;\n\
                arm(#code if item == {\n\
                    case .ONE; print(\"nested\\n\");\n\
                    case .TWO; print(\"nested\\n\");\n\
                });\n\
            case .LEAF; print(\"leaf\\n\");\n\
        });\n\
    }\n\
}\n";

fn check_errors(s: &Session, uri: &DocumentUri) -> Vec<String> {
    s.diagnostics(uri)
        .unwrap()
        .into_iter()
        .filter(|d| d.code == DiagnosticCode::Check)
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_backtick_declaration_made_by_an_insert_is_known_to_later_inserted_strings() {
    let dir = project(
        "inserted-backtick",
        &[
            ("main.jai", MAIN),
            ("arm.jai", MACRO),
            ("module.jai", MODULE),
        ],
    );
    let (mut s, uri, _) = open_file(&dir, "main.jai");
    let macro_uri = open_from_disk(&mut s, &dir, "arm.jai").0;

    assert_eq!(check_errors(&s, &uri), Vec::<String>::new());
    assert_eq!(check_errors(&s, &macro_uri), Vec::<String>::new());
}
