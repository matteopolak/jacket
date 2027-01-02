// Conformance checks for docs/spec/compile-time/metaprogram.md. A metaprogram creates plugins, drives their
// hooks over the messages of a workspace, and keeps their state in a struct of its own.
#import "Basic";
#import "Compiler";
#import "Metaprogram_Plugins";
#import "String";

// A plugin keeps long-term state in a struct that starts with the base plugin. Its functions
// receive the base pointer and cast it back to reach the state.
Counting_Plugin :: struct {
    using #as base: Metaprogram_Plugin;
    name: string;
    messages: s64;
    completed: bool;
    finished: bool;
    options_seen: s64;
}

counting_init :: (p: *Metaprogram_Plugin, options: [] string) -> bool {
    me := cast(*Counting_Plugin) p;

    me.options_seen = options.count;

    return true;
}

counting_message :: (p: *Metaprogram_Plugin, message: *Message) {
    me := cast(*Counting_Plugin) p;

    me.messages += 1;

    if message.kind == .COMPLETE me.completed = true;
}

counting_finish :: (p: *Metaprogram_Plugin) {
    (cast(*Counting_Plugin) p).finished = true;
}

make_counting_plugin :: (name: string) -> *Counting_Plugin {
    plugin := New(Counting_Plugin);

    plugin.name = name;
    plugin.init = counting_init;
    plugin.message = counting_message;
    plugin.finish = counting_finish;

    return plugin;
}

check_plugins :: () {
    // Several plugins run from one custom metaprogram.
    plugins: [..] *Metaprogram_Plugin;

    array_add(*plugins, make_counting_plugin("first"));
    array_add(*plugins, make_counting_plugin("second"));

    w := compiler_create_workspace("plugins");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);

    for plugins {
        it.workspace = w;
        assert(it.init(it, string.["one", "two"]), "init accepts its options");
    }

    compiler_begin_intercept(w);
    add_build_string("main :: () {}", w);

    while true {
        message := compiler_wait_for_message();

        for plugins it.message(it, message);

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);

    for plugins it.finish(it);

    for plugins {
        me := cast(*Counting_Plugin) it;

        assert(me.options_seen == 2, "state set in init stays in the plugin");
        assert(me.messages > 0 && me.completed, "every plugin saw the messages through COMPLETE");
        assert(me.finished, "finish ran after the last message");
    }

    first := cast(*Counting_Plugin) plugins[0];
    second := cast(*Counting_Plugin) plugins[1];

    assert(first.name == "first" && second.name == "second" && first.messages == second.messages, "plugins keep separate state");

    // `init_plugins` with no requests succeeds and creates none.
    requests: [] Plugin_To_Create;
    created: [..] *Metaprogram_Plugin;

    assert(init_plugins(requests, *created, w) && created.count == 0, "init_plugins with no plugins");
}

#run check_plugins();

// A test framework written this way finds tests by their names among the typechecked
// declarations of a workspace.
discover_tests :: () {
    w := compiler_create_workspace("discovery");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("test_add :: () {} helper :: () {} test_remove :: () {} main :: () { test_add(); helper(); test_remove(); }", w);

    found := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;

        if message.kind != .TYPECHECKED continue;

        for (cast(*Message_Typechecked) message).procedure_headers {
            if begins_with(it.expression.name, "test") found += 1;
        }
    }

    compiler_end_intercept(w);

    assert(found == 2, "two procedures begin with test");
}

#run discover_tests();

main :: () {
    print("ok\n");
}

// test.interpreter_only: true
