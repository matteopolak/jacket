//! An enum module parameter takes from an import what a declaration of its type takes.
//!
//! Ours: an enum parameter converts its argument as a declaration does.

use jaic::diagnostics::Code;
use test_support::compiler::compile_with_modules as compile;

const DEFAULTED: &str = "#module_parameters (E := Kind.X);\nKind :: enum { X; Y; }\n";
const DECLARED: &str = "#module_parameters (E: Kind = .X) { Kind :: enum { X; Y; } }\n";

fn import(module: &str, argument: &str) -> Result<(), Code> {
    let main = format!("#import \"Lib\"(E={argument});\nmain :: () {{ }}");

    compile(&main, &[("Lib", module)]).map_err(|error| error.code)
}

#[test]
fn a_member_is_accepted() {
    assert_eq!(import(DEFAULTED, ".Y"), Ok(()));
    assert_eq!(import(DECLARED, ".Y"), Ok(()));
}

#[test]
fn what_a_declaration_of_the_enum_refuses_is_refused() {
    for argument in ["\"zz\"", "true", "7.5"] {
        assert_eq!(
            import(DEFAULTED, argument),
            Err(Code::TypeMismatch),
            "E={argument}"
        );
    }
}

#[test]
fn a_default_that_compares_members_takes_a_bool() {
    let module = "#module_parameters (SAME := Kind.X == Kind.Y);\nKind :: enum { X; Y; }\n\
                  #assert SAME;\n";

    let main = "#import \"Lib\"(SAME=true);\nmain :: () {}";

    assert_eq!(
        compile(main, &[("Lib", module)]).map_err(|e| e.message),
        Ok(())
    );
}

/// `x: Kind = 3` and `x: Flags = 0` are accepted, so the parameter accepts them too.
#[test]
fn what_a_declaration_of_the_enum_accepts_is_accepted() {
    let flags = "#module_parameters (E := Flags.A);\nFlags :: enum_flags { A; B; }\n\
                 #assert cast(int) E == 0 || cast(int) E == 3;\n";

    for argument in ["3", "0"] {
        assert_eq!(import(DEFAULTED, argument), Ok(()), "E={argument}");
        assert_eq!(import(DECLARED, argument), Ok(()), "E={argument}");
        assert_eq!(import(flags, argument), Ok(()), "E={argument}");
    }
}

#[test]
fn a_number_takes_the_enums_type_inside_the_module() {
    let declared = "#module_parameters (E := Kind.X);\nKind :: enum { X; Y; }\n\
                    #assert type_of(E) == Kind && E == .Y;\n";
    let header = "#module_parameters (E := Kind.X) {\n    Kind :: enum { X; Y; }\n}\n\
                  #assert type_of(E) == Kind && E == .Y;\n";

    for module in [declared, header] {
        for argument in ["1", ".Y"] {
            assert_eq!(import(module, argument), Ok(()), "E={argument}");
        }
    }
}

#[test]
fn a_default_the_import_replaces_is_not_computed() {
    let module = "#module_parameters (M := 4, N := 100 / M);\n#assert M == 0 && N == 7;\n";
    let main = "#import \"Lib\"(M = 0, N = 7);\nmain :: () {}";

    assert_eq!(
        compile(main, &[("Lib", module)]).map_err(|e| e.message),
        Ok(())
    );
}

#[test]
fn a_string_is_not_the_value_of_an_enum_the_header_block_declares() {
    assert_eq!(import(DECLARED, "\"zz\""), Err(Code::TypeMismatch));
}

#[test]
fn a_default_that_is_no_enum_leaves_the_argument_its_type() {
    let module = "#module_parameters (E := Limits.MAX);\nLimits :: struct { MAX :: 4; }\n\
                  take :: () { x: u8 = E; }\n";

    assert_eq!(import(module, "3"), Ok(()));
}

/// An argument without a name is found by the parameter's place.
#[test]
fn a_positional_argument_reaches_a_type_the_module_declares() {
    let aliased = "#module_parameters (N: Index);\nIndex :: u32;\n#assert N == 5;\n";

    for (module, argument) in [(DEFAULTED, "1"), (aliased, "5")] {
        let main = format!("#import \"Lib\"({argument});\nmain :: () {{ }}");
        let compiled = compile(&main, &[("Lib", module)]).map_err(|error| error.code);

        assert_eq!(compiled, Ok(()), "{module}");
    }
}
