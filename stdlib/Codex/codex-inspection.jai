// Returns the file a code node was loaded from and the module that file belongs to.
//
// Both are null when `node` is null or has no enclosing file.
// Sources: [@jblow-stream-2022-07-11-bananas-resurrection, 0:22:42], [@jblow-stream-2022-07-11-bananas-resurrection, 3:45:02], [@jblow-stream-2022-07-07-bananas-resurrections, 1:29:50]
get_file_and_module :: (node: *Code_Node) -> (file: *Message_File, import: *Message_Import) {
    if !node || !node.enclosing_load return null, null;
    return node.enclosing_load, node.enclosing_load.enclosing_import;
}

// Returns whether `ident` resolves to a global declaration. A null or unresolved identifier gives false.
// Sources: [@jblow-stream-2022-07-11-bananas-resurrection, 0:22:42], [@jblow-stream-2022-07-07-bananas-resurrections, 1:29:50]
is_global_ident :: (ident: *Code_Ident) -> bool {
    return ident != null && ident.resolved_declaration != null && (ident.resolved_declaration.flags & .IS_GLOBAL) != 0;
}

#scope_file
#import "Compiler";
