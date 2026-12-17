#import "Extensions/Testing";

parameterized_imports_are_distinct_modules :: () {
    #if OS != .WASM {
        expect(type_info(T1.Thread).name == "Thread" && type_info(T2.Thread).name == "Thread");
    }
} @test

#scope_file

H1 :: #import "Hash_Table";
H2 :: #import "Hash_Table"(COUNT_COLLISIONS = false);

// The Thread module does not build for wasm; the test is skipped there and its body left out.
#if OS != .WASM {
    T1 :: #import "Thread";
    T2 :: #import "Thread"(LOAD_THREAD_GROUP = true);

    #assert H1.Table(string, s64) != H2.Table(string, s64);
    #assert T1.Thread != T2.Thread;
}
// Ours: how jaic builds the module for each target
