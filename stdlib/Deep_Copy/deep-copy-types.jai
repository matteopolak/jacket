#import "Hash_Table";

// Options for `Deep_Copy`: a proc to rewrite every string it copies, and whether to follow
// pointers to structs.
// Sources: [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:17:45]
Deep_Copy_Config :: struct {
    string_mapper_proc: (input: string, data: *void) -> (output: string);
    string_mapper_data: *void;
    follow_struct_pointers := true;
}

// Remembers which source pointers were already copied, so shared and cyclic data is copied once.
// Pass one to several `Deep_Copy` calls to keep that sharing across them. `table` goes from a source
// address to its copy and how many bytes that copy holds.
// Sources: [@jblow-stream-2020-01-08-programming-compiler-stuff, 1:42:20], [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 1:01:58], [@jblow-2018-05-29-scope-speedup-part-3, 2:24:16]
Pointer_Map :: struct {
    table: Table(*void, Copied);
}

#scope_module
// A copy made from one source address.
Copied :: struct {
    using #as copy: *void;
    bytes: s64;
}

// How many helpers have run.
helper_count := 0;
// The seconds spent in helpers.
time_total: float64;
