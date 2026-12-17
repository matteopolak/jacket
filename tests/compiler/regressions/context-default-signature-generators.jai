// Two files' `#insert #run` generators call a procedure whose parameter takes its type from the
// default `context.allocator`, as Basic's builder_to_string does. Typing that default must not lay
// out the Context, which runs every pending `#insert` first: the module's generator would call the
// procedure while its signature is half made, and the names it inserts would never be declared.
#import "Basic";
#import,file "modules/Context_Default_Shared/module.jai";
Generator :: #import,file "modules/Context_Default_Generator/module.jai";

generate :: () -> string {
    return copy_text("from_main :: () -> int { return 1; }");
}

#insert #run generate();

main :: () {
    assert(from_main() == 1);
    assert(Generator.from_module() == 3);
    print("ok\n");
}
// Cites: [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:47:34]
