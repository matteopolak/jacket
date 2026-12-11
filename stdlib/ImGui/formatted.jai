// Hand-written beside the generated declarations: the names and argument forms that public code calls
// the API with. The calls that take a C format string also take a Jai format string and its arguments,
// formatted as `print` formats them; the text goes to ImGui as one `%s` argument, so a `%` in it is shown
// as written.

#scope_file

#import "Basic";

// `format` and `args` as `print` writes them, as a C string in temporary storage.
c_text :: (format: string, args: ..Any) -> *u8 {
    return temp_c_string(tprint(format, ..args));
}

// The C format that shows one C string argument as it is.
AS_IS :: "%s";

#scope_export

ImGuiContext :: Context;

Text :: (format: string, args: ..Any) {
    text := tprint(format, ..args);

    TextUnformatted(text.data, text.data + text.count);
}

// `Text`, in the color `col`.
TextColored :: (col: ImVec4, format: string, args: ..Any) {
    PushStyleColor(.Text, col);
    Text(format, ..args);
    PopStyleColor();
}

TextDisabled :: (format: string, args: ..Any) { TextDisabled(AS_IS.data, c_text(format, ..args)); }
TextWrapped :: (format: string, args: ..Any) { TextWrapped(AS_IS.data, c_text(format, ..args)); }
LabelText :: (label: string, format: string, args: ..Any) { LabelText(temp_c_string(label), AS_IS.data, c_text(format, ..args)); }
BulletText :: (format: string, args: ..Any) { BulletText(AS_IS.data, c_text(format, ..args)); }
SetTooltip :: (format: string, args: ..Any) { SetTooltip(AS_IS.data, c_text(format, ..args)); }
LogText :: (format: string, args: ..Any) { LogText(AS_IS.data, c_text(format, ..args)); }

TreeNode :: (str_id: string, format: string, args: ..Any) -> bool {
    return TreeNode(temp_c_string(str_id), AS_IS.data, c_text(format, ..args));
}

TreeNodeEx :: (str_id: string, flags: TreeNodeFlags, format: string, args: ..Any) -> bool {
    return TreeNodeEx(temp_c_string(str_id), flags, AS_IS.data, c_text(format, ..args));
}
