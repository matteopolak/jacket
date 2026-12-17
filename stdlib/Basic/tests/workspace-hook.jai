// get_current_workspace works in a constant's #run.
WORKSPACE :: #run get_current_workspace();
#assert WORKSPACE >= 0;

main :: () {
    write_string("ok\n");
}

// Ours: how jaic exposes the workspace to the module
//= stdout
//| ok
