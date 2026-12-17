// Canonical preloaded #compiler primitive, in global and procedure-local #run.
#import "Basic";
C :: #import "Compiler";

root_workspace :: #run get_current_workspace();
first_child :: #run C.compiler_create_workspace("empty-first");
second_child :: #run C.compiler_create_workspace("empty-second");

selected_in_procedure :: () -> Workspace {
    selected :: #run get_current_workspace();
    return selected;
}

main :: () {
    assert(selected_in_procedure() == root_workspace);
    assert(root_workspace != first_child && root_workspace != second_child);
    assert(first_child != second_child);
    print("ok\n");
}
// Cites: [@valigo-2026-06-16-power-simplicity-jai, 0:02:55], [@unofficial-abner-coimbre-2019-01-11-2-jai-wednesday-workspaces, 0:23:24]
