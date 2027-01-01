// The order of the items in a `TYPECHECKED` message, how often `TYPECHECKED_ALL_WE_CAN` repeats and
// what a failed build sends.
// Page: docs/spec/extensions/metaprogram-extensions.md, "Compiler messages".
// Ours: no public source states these.
#import "Basic";
#import "Compiler";
#import "String";

// What one build sent.
Build :: struct {
    // The names in each `TYPECHECKED` message, in the order its lists hold them.
    items: String_Builder;
    // The kinds of the other messages, without `FILE` and `IMPORT`.
    kinds: [..] Message.Kind;
    phases: [..] Message_Phase.Phase;
    // `TYPECHECKED` messages since the last `TYPECHECKED_ALL_WE_CAN`.
    unfollowed: int;
    checks: int;
    error_code: type_of(Message_Complete.error_code);
}

build :: (source: string, add_at_first_check := "") -> Build {
    w := compiler_create_workspace("messages");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);
    result: Build;

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .FILE; continue;
            case .IMPORT; continue;
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;

                result.unfollowed += 1;

                for typechecked.declarations print_to_builder(*result.items, "d:% ", it.expression.name);
                for typechecked.procedure_headers print_to_builder(*result.items, "h:% ", it.expression.name);
                for typechecked.procedure_bodies print_to_builder(*result.items, "b:% ", it.expression.header.name);
            case .PHASE;
                phase := (cast(*Message_Phase) message).phase;

                array_add(*result.kinds, message.kind);
                array_add(*result.phases, phase);

                if phase == .TYPECHECKED_ALL_WE_CAN {
                    result.checks += 1;
                    result.unfollowed = 0;

                    if result.checks == 1 && add_at_first_check add_build_string(add_at_first_check, w);
                }
            case;
                array_add(*result.kinds, message.kind);
        }

        if message.kind == .COMPLETE {
            result.error_code = (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);
    // The failures below are meant: they do not fail the build of this file.
    compiler_set_workspace_status(.OK, w);

    return result;
}

SOURCE :: #string DONE
later :: () -> int { return first() + second(); }
second :: () -> int { return 2; }
first :: () -> int { return 1; }
main :: () { later(); }
DONE

// The default of a struct that nothing uses is checked late, and needs a procedure of a module.
LATE_DEFAULT :: #string DONE
M :: #import,string "T :: struct { p: () = hidden; } hidden :: () {}";
Holder :: struct { member: M.T; }
main :: () {}
DONE

item_order :: () {
    once := build(SOURCE);
    again := build(SOURCE);
    first := builder_to_string(*once.items);

    assert(first.count > 0 && first == builder_to_string(*again.items), "the items changed order between two builds");
}

repeated_checks :: () {
    plain := build(SOURCE);

    assert(plain.checks >= 1 && plain.unfollowed == 0, "items follow the last check: %", plain.unfollowed);

    added := build(SOURCE, "added :: () {}\n");

    assert(added.checks >= 2 && added.unfollowed == 0, "added code: % checks, % messages after the last", added.checks, added.unfollowed);

    late := build(LATE_DEFAULT);

    assert(contains(builder_to_string(*late.items), "b:hidden "), "the default's procedure is not reported");
    assert(late.unfollowed == 0, "a default's procedure follows the last check");
}

failed_builds :: () {
    check :: (result: Build, what: string) {
        kinds := result.kinds;

        assert(result.error_code != .NONE, "%: the build did not fail", what);
        assert(kinds.count >= 2 && kinds[kinds.count - 1] == .COMPLETE && kinds[kinds.count - 2] == .ERROR, "%: ends with %", what, kinds);

        for result.phases assert(it != .ALL_TARGET_CODE_BUILT, "%: code was built", what);
    }

    parsing := build("main :: () { x := ; }\n");

    check(parsing, "syntax error");
    assert(parsing.phases.count == 0, "syntax error: phases %", parsing.phases);

    checking := build("main :: () { x: int = \"text\"; }\n");

    check(checking, "type error");

    for checking.phases assert(it == .ALL_SOURCE_CODE_PARSED || it == .TYPECHECKED_ALL_WE_CAN, "type error: phase %", it);

    module := build("#import \"No_Such_Module\";\nmain :: () {}\n");

    check(module, "missing module");
    assert(module.kinds[module.kinds.count - 3] == .FAILED_IMPORT, "missing module: %", module.kinds);
}

#run {
    item_order();
    repeated_checks();
    failed_builds();
}

main :: () {}

// test.interpreter_only: true
