// A `#run` that makes a workspace: it changes the compiler's state.
C :: #import "Compiler";

made :: #run () -> bool {
    C.compiler_create_workspace("cache-stats-fixture");
    return true;
} ();
