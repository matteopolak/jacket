// Rewrites `<<pointer` dereferences in source files to `(pointer).*`.
//
// The plugin ([My_Plugin], with [init], [gather] and [finish]) collects every `<<` dereference in the
// typechecked code outside generated strings, sorts the edits per file, and logs each one. It changes
// nothing on disk unless it is started with the `write` option; any other option is an error. Edits are
// skipped when source locations are invalid or overlap, and a file is not written if it changed since the
// plugin read it.

// One replacement of a source range by `new_text`.
Single_Rewrite :: struct {
    l0, c0, l1, c1: s32;
    new_text: string;
}

// A source file the plugin has read, with the edits planned for it.
File_To_Rewrite :: struct {
    filename: string;
    single_rewrites: [..] Single_Rewrite;
    full_data: string;
    lines: [] string;
}

// The rewrite plugin's state. The metaprogram plugin base comes first, so a pointer to it converts to a
// pointer to the plugin.
My_Plugin :: struct {
    #as using base: Metaprogram_Plugin;
    files_to_rewrite: Table(*Message_File, File_To_Rewrite);
    write_mode := false;
}

#load "../internal/developer-tools/rewrite.jai";

#scope_file
#import "Compiler";
#import "Hash_Table";
