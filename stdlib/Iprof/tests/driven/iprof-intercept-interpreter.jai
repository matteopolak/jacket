#import "Basic";
Env_Output :: #import "Extensions/Environment";
#import "Compiler";
I :: #import "Iprof"(USE_GRAPHICS = false);

#run {
    p := I.get_plugin();
    p.workspace = compiler_create_workspace("Original interpreted edited profiler body");
    options := get_build_options(p.workspace);
    options.output_type = .NO_OUTPUT;
    array_reset(*options.import_path);
    array_add(*options.import_path, tprint("%../../../../tests/compiler/profiler-modules", #filepath));
    set_build_options(options, p.workspace);
    destination := tprint("%/profiler-codex-interpreted-edited.csv", Env_Output.output_directory());

    assert(I.init(p, .["-min_size", "0", "-csv", destination]));
    flags: Intercept_Flags;

    I.before_intercept(p, *flags);
    compiler_begin_intercept(p.workspace, flags);
    I.add_source(p);
    add_build_file(tprint("%iprof-modules-input.jai", #filepath), p.workspace);
    run_added, completed: bool;
    setup_seen: bool;

    while true {
        event := compiler_wait_for_message();
        if !event break;

        I.message(p, event);

        if event.kind == .TYPECHECKED {
            for tc: (cast(*Message_Typechecked) event).procedure_bodies {
                if tc.expression && tc.expression.header && tc.expression.header.name == "__independent_profile_setup_zones" setup_seen = true;
            }
        }

        // `main` can run once the plugin's zone setup is part of the program.
        if event.kind == .PHASE && (cast(*Message_Phase) event).phase == .TYPECHECKED_ALL_WE_CAN && setup_seen && !run_added {
            add_build_string("#run main();", p.workspace);
            run_added = true;
        }

        if event.kind == .COMPLETE {
            assert((cast(*Message_Complete) event).error_code == .NONE);
            completed = true;
            break;
        }
    }

    compiler_end_intercept(p.workspace);
    I.finish(p);
    p.shutdown(p);
    assert(completed && run_added);
}

main :: () {
    print("ok\n");
}
