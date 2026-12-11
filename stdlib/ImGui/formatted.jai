// Hand-written beside the generated declarations: the names and argument forms that public code calls
// the API with. The generated declarations already give each call that takes a C format string a Jai
// format string and its arguments; these add the forms whose label or id is a Jai string too.

#scope_file

#import "Basic";

#scope_export

// The type of the library's context, as the name `ImGuiContext` that public code gives it.
// Sources: [@qiekn/mewlife, modules/imgui_sgpu/ui.jai:10]
ImGuiContext :: Context;

// Starts a tree node whose id is a Jai string and whose label is a Jai format string with its arguments.
// Sources: [@qiekn/mewlife, src/draw_imgui.jai:60]
TreeNode :: (str_id: string, format: string, args: ..Any) -> bool {
    return TreeNode(temp_c_string(str_id), format, ..args);
}

// The same with `flags`.
// Sources: [@okmatija/prizm, source/ui_utils.jai:351]
TreeNodeEx :: (str_id: string, flags: TreeNodeFlags, format: string, args: ..Any) -> bool {
    return TreeNodeEx(temp_c_string(str_id), flags, format, ..args);
}
