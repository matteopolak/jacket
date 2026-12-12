// Full public formatter schema projection for the independent Rust parser and the actual benchmark.
// Example: value := project_settings(config); defer Json.free(*value, Json.Json_Decoded);
Json :: #import "Extensions/Json";

project_settings :: (config: $T) -> Json.Json_Value {
    resolved := Json.json_object();

    Json.set(*resolved, "indent-width", Json.json_string(tprint("%", formatInt(config.indent_width))));
    Json.set(*resolved, "case-indent", Json.json_string(tprint("%", formatInt(ifx config.case_indent < 0 then config.indent_width else config.case_indent))));
    Json.set(*resolved, "case-body-indent", Json.json_string(tprint("%", formatInt(ifx config.case_body_indent < 0 then config.indent_width else config.case_body_indent))));
    Json.set(*resolved, "max-blank-lines", Json.json_string(tprint("%", formatInt(config.max_blank_lines))));
    Json.set(*resolved, "max-width", Json.json_string(tprint("%", formatInt(config.max_width))));
    Json.set(*resolved, "brace-style", Json.json_string(ifx config.brace_style == .PRESERVE then "\"preserve\"" else "\"same_line\""));
    Json.set(*resolved, "blank-lines-between-items", Json.json_string(ifx config.blank_lines_between_items then "true" else "false"));
    Json.set(*resolved, "blank-line-after-declarations", Json.json_string(ifx config.blank_line_after_declarations then "true" else "false"));
    Json.set(*resolved, "blank-lines-around-blocks", Json.json_string(ifx config.blank_lines_around_blocks then "true" else "false"));
    Json.set(*resolved, "blank-line-between-cases", Json.json_string(ifx config.blank_line_between_cases then "true" else "false"));
    Json.set(*resolved, "blank-line-before-comments", Json.json_string(ifx config.blank_line_before_comments then "true" else "false"));
    Json.set(*resolved, "blank-line-after-guards", Json.json_string(ifx config.blank_line_after_guards then "true" else "false"));
    Json.set(*resolved, "blank-line-before-return", Json.json_string(ifx config.blank_line_before_return then "true" else "false"));
    Json.set(*resolved, "format-doc-examples", Json.json_string(ifx config.format_doc_examples then "true" else "false"));
    overrides := Json.json_object();
    for config.doc_format Json.set(*overrides, it.key, Json.json_string(it.value));

    ignore := Json.json_array();
    for config.ignore Json.push(*ignore, Json.json_string(it));

    result := Json.json_object();

    Json.set(*result, "resolved", resolved);
    Json.set(*result, "overrides", overrides);
    Json.set(*result, "ignore", ignore);

    return result;
}
