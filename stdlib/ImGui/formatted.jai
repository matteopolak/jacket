// Hand-written beside the generated declarations: the names and argument forms that public code calls
// the API with. The generated declarations already give each call that takes a C format string a Jai
// format string and its arguments; these add the forms whose label or id is a Jai string too.

#scope_file

#import "Basic";

#scope_export

ImGuiContext :: Context;

LabelText :: (label: string, format: string, args: ..Any) {
    LabelText(temp_c_string(label), format, ..args);
}

TreeNode :: (str_id: string, format: string, args: ..Any) -> bool {
    return TreeNode(temp_c_string(str_id), format, ..args);
}

TreeNodeEx :: (str_id: string, flags: TreeNodeFlags, format: string, args: ..Any) -> bool {
    return TreeNodeEx(temp_c_string(str_id), flags, format, ..args);
}
