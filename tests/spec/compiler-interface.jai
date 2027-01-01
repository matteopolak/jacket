// Checks the rules of docs/spec/compile-time/compiler-interface.md. The Compiler module is a library for code that
// runs at compile time, so the checks are #run blocks.
#import "Basic";
#import "Compiler";

// Code retrieval: compiler_get_code turns a node tree back into code, with an optional second
// argument that supplies the scope to copy into the result.
rebuild :: (code: Code) -> Code {
    root := compiler_get_nodes(code);
    return compiler_get_code(root);
}

rebuild_in_scope :: (code: Code, scope_source: Code) -> Code {
    root := compiler_get_nodes(code);
    return compiler_get_code(root, scope_source);
}

// "Code retrieval": the second argument's scope is the one the returned Code resolves its names in.
scope_with_a_name :: () -> Code {
    ONLY_HERE :: 50;

    return #code 0;
}

name_in_scope_of :: (scope_source: Code) -> Code {
    root := compiler_get_nodes(#code ONLY_HERE);

    return compiler_get_code(root, scope_source);
}

FROM_OTHER_SCOPE :: #run name_in_scope_of(#run scope_with_a_name());

total := 0;

add_plain :: (code: Code) #expand {
    copy :: #run rebuild(code);
    #insert copy;
}

add_scoped :: (code: Code, scope_source: Code) #expand {
    copy :: #run rebuild_in_scope(code, scope_source);
    #insert copy;
}

#run {
    // The workspace's own options are readable from compile-time code.
    assert(get_build_options().os_target == OS);

    // Reporting: a warning is reported without failing the compile; info is also accepted.
    compiler_report("compiler-interface: this warning is expected", mode = .WARNING);
    compiler_report("compiler-interface: a note", mode = .INFO);
}

main :: () {
    add_plain(#code total += 5);
    add_scoped(#code total += 7, #code,null);
    assert(total == 12);
    from_other_scope := #insert FROM_OTHER_SCOPE;

    assert(from_other_scope == 50);

    // The compiler is available to code that runs at compile time and not to the running program.
    assert(!#compile_time);

    RUNS_AT_COMPILE_TIME :: #run -> bool {
        return #compile_time;
    };

    assert(RUNS_AT_COMPILE_TIME);
}

// test.interpreter_only: true
// test.warning_contains: "compiler-interface: this warning is expected"
