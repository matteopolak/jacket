#scope_module
#import "Basic";

tool_path_join :: (root: string, suffix: string) -> string {
    root := root;
    while root.count > 1 && (root[root.count - 1] == #char "/" || root[root.count - 1] == #char "\\") root.count -= 1;

    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, root);
    if root.count > 0 && root[root.count - 1] != #char "/" && root[root.count - 1] != #char "\\" append(*builder, "/");

    append(*builder, suffix);

    return builder_to_string(*builder);
}

#scope_file
