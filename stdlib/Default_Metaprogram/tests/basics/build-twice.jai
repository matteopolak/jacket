// The default build runs twice in one compilation.
D :: #import "Default_Metaprogram";
using #import "Basic";

run_build_twice :: () {
    D.build();
    D.build();
}
