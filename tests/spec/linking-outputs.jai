// Spec conformance: docs/spec/modules/build-system.md (library outputs and custom link commands)
#import "Basic";
#import "Compiler";
#import "File";
#import "File_Utilities";
#import "Process";
#if OS != .WINDOWS posix :: #import "POSIX";

LIBRARY_SOURCE :: #string JAI
#program_export
answer :: () -> s32 #c_call { return 42; }
JAI

PROGRAM_SOURCE :: #string JAI
main :: () {}
JAI

FOLDER :: "spec_linking_outputs";

Built :: struct {
    path: string;
    write_failed: bool;
    objects: s64;
    linker_exit_code: s32;
}

// Builds `source` into `FOLDER` as `name`, linking it here when `custom` is set.
build :: (name: string, source: string, type: Build_Options.Output_Type, custom := false) -> Built {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = type;
    options.output_executable_name = name;
    options.output_path = FOLDER;
    options.intermediate_path = tprint("%/obj", FOLDER);
    options.use_custom_link_command = custom;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);
    built: Built;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;

            if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND {
                built.objects = phase.compiler_generated_object_files.count;
                args: [..] string;

                array_add(*args, "cc", "-o", phase.executable_name);
                array_add(*args, ..phase.compiler_generated_object_files);
                array_add(*args, ..phase.system_libraries);
                array_add(*args, ..phase.user_libraries);
                result := run_command(..args);

                phase.linker_exit_code = result.exit_code;
                compiler_custom_link_command_is_complete(w);
            }

            if phase.phase == .POST_WRITE_EXECUTABLE {
                built.path = copy_string(phase.executable_name);
                built.write_failed = phase.executable_write_failed;
                built.linker_exit_code = phase.linker_exit_code;
            }
        }

        if message.kind == .COMPLETE {
            complete := cast(*Message_Complete) message;
            assert(complete.error_code == .NONE, "workspace % failed: %", name, complete.error_code);
            break;
        }
    }

    compiler_end_intercept(w);

    return built;
}

check :: () {
    make_directory_if_it_does_not_exist(FOLDER);

    // The compiler produces dynamic and static libraries.
    for type: Build_Options.Output_Type.[.DYNAMIC_LIBRARY, .STATIC_LIBRARY] {
        built := build(tprint("spec_%", type), LIBRARY_SOURCE, type);

        assert(!built.write_failed && file_exists(built.path), "% was not written: %", type, built.path);

        // A program can load a dynamic library while it runs.
        #if OS != .WINDOWS {
            if type == .DYNAMIC_LIBRARY {
                library := posix.dlopen(temp_c_string(built.path), posix.RTLD_NOW);

                assert(library != null, "% does not load", built.path);
                answer := cast(() -> s32 #c_call) posix.dlsym(library, "answer");

                assert(answer() == 42);
                posix.dlclose(library);
            }
        }
    }

    // A custom link command takes over the link step, from the objects the compiler wrote.
    #if OS != .WINDOWS {
        linked := build("spec_custom_link", PROGRAM_SOURCE, .EXECUTABLE, true);
        assert(linked.objects > 0, "no objects to link");
        assert(linked.linker_exit_code == 0 && !linked.write_failed && file_exists(linked.path));
    }

    delete_output :: (info: *File_Visit_Info, _: *void) {
        file_delete(info.full_name);
    }

    visit_files(FOLDER, true, cast(*void) null, delete_output);
    delete_directory(tprint("%/obj", FOLDER));
    assert(delete_directory(FOLDER), "% is not empty", FOLDER);
}

#run,host check();

main :: () {}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.interpreter_only: true
// test.workspace_output: true
// test.required_capabilities: ["host linker"]
