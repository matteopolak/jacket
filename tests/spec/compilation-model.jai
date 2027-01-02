// Checks the rules of docs/spec/compile-time/compile-time-execution.md.
#import "Basic";
#import "Compiler";

// "Compilation modes": the code of an imported module is type checked only when something uses it, so
// the error in `unsound` does not show here.
Partly_Wrong :: #import,file "modules/Spec_Unused_Error.jai";

// Compilation order: declarations may appear in any order, and each use finds its declaration.
main :: () {
    assert(later_function(2) == 2 * LATER_CONSTANT + later_global);
    value := Later_Struct.{ later_constant_in_struct() };

    assert(value.field == 5);
    assert(Later_Enum.SECOND == .SECOND && cast(int) Later_Enum.SECOND == 1);
    assert(from_a_nested_call() == 4);
    assert(PLACEHOLDER_DEFINED_BY_METAPROGRAM == 17);
    assert(called_before_a_metaprogram_adds_it() == 21);
    assert(Partly_Wrong.sound() == 7);
}

later_function :: (n: int) -> int {
    return n * LATER_CONSTANT + later_global;
}

from_a_nested_call :: () -> int {
    return middle() + 1;
}

middle :: () -> int {
    return innermost() + 1;
}

innermost :: () -> int {
    return 2;
}

later_constant_in_struct :: () -> int {
    return LATER_CONSTANT + 2;
}

Later_Struct :: struct {
    field: int;
}

Later_Enum :: enum {
    FIRST;
    SECOND;
}

LATER_CONSTANT :: 3;
later_global := 11;

// A name a metaprogram introduces at global scope is not reported as undeclared while the program is being read.
#placeholder PLACEHOLDER_DEFINED_BY_METAPROGRAM;
#run add_build_string("PLACEHOLDER_DEFINED_BY_METAPROGRAM :: 17;", -1);

// A function may call one that a metaprogram adds later.
#placeholder added_by_string;

called_before_a_metaprogram_adds_it :: () -> int {
    return added_by_string();
}

#run add_build_string("added_by_string :: () -> int { return 21; }", -1);

// "Errors and warnings": an undeclared name is reported only after every file has been compiled, as a
// later file can still declare it.
#run {
    w := compiler_create_workspace("declared later");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("main :: () { x := declared_in_a_later_file(); }", w);
    add_build_string("declared_in_a_later_file :: () -> int { return 1; }", w);

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE, "a later file declares the name");
            break;
        }
    }

    compiler_end_intercept(w);
}

// A generic procedure is checked where it is used, so a flaw in its body appears at a use and not before.
never_used_generic :: (value: $T) {
    value.no_such_member();
}

// The default metaprogram checks calls that give a format fewer arguments than it names; this is a warning.
too_few_arguments :: () -> string {
    return tprint("% %", 1);
}

// The compiler runs the default metaprogram under every compile: the workspace has the options it set.
#run {
    options := get_build_options();
    assert(options.output_type == .EXECUTABLE || options.output_type == .NO_OUTPUT);
    assert(options.entry_point_name == "main");
    assert(options.os_target == OS && options.cpu_target == CPU);
}

// Messages: a workspace compiled by a metaprogram reports FILE, then PHASE, then COMPLETE, in that order of kinds.
SOURCE :: #string JAI
helper :: () -> int { return 1; }
JAI

#run {
    w := compiler_create_workspace("messages");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(SOURCE, w);

    saw_file := false;
    saw_typechecked := false;
    saw_complete := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .FILE saw_file = true;

        if message.kind == .TYPECHECKED {
            assert(saw_file);
            saw_typechecked = true;
        }

        if message.kind == .COMPLETE {
            assert(saw_typechecked && !saw_complete);
            saw_complete = true;
            break;
        }
    }

    compiler_end_intercept(w);
    assert(saw_complete);
}

// test.interpreter_only: true
// test.warning_contains: "incorrect number of arguments supplied to `tprint`"
