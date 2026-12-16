// A plugin that sets handle_one_option, and no init, is given its options one at a time.
using #import "Basic";
C :: #import "Compiler";
M :: #import "Metaprogram_Plugins";

#run,stallable {
    workspace := C.compiler_create_workspace("Option handler test");

    assert(workspace >= 0);
    defer C.compiler_destroy_workspace(workspace);
    requests: [1] M.Plugin_To_Create;
    requests[0].name = "Options_Probe";
    defer array_free(requests[0].options);
    initialized: [..] *C.Metaprogram_Plugin;

    defer array_free(initialized);
    assert(M.init_plugins(requests, *initialized, workspace));

    for option: string.["-flag", "-pair", "x", "-flag"] array_add(*requests[0].options, option);

    assert(M.init_plugins(requests, *initialized, workspace));
    array_add(*requests[0].options, "-unknown");
    assert(!M.init_plugins(requests, *initialized, workspace));
    array_reset(*requests[0].options);
    array_add(*requests[0].options, "-pair");
    assert(!M.init_plugins(requests, *initialized, workspace));
    print("ok\n");
}

main :: () {}

//= exit 0
