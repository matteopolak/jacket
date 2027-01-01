// Shared by the compile-time halves of Args, Csv, Json and Toml: renaming rules for keys, quoting
// strings into generated source, and naming a type in a diagnostic. `#load`ed into each module, so
// it adds no public names.

#scope_module

// ---- renaming ----

Rename_Rule :: enum u8 {
    NONE;
    LOWERCASE;
    UPPERCASE;
    CAMEL;
    PASCAL;
    SNAKE;
    SCREAMING_SNAKE;
    KEBAB;
    SCREAMING_KEBAB;
}

parse_rule :: (text: string) -> Rename_Rule, bool {
    if text == "lowercase" return .LOWERCASE, true;
    if text == "UPPERCASE" return .UPPERCASE, true;
    if text == "camelCase" return .CAMEL, true;
    if text == "PascalCase" return .PASCAL, true;
    if text == "snake_case" return .SNAKE, true;
    if text == "SCREAMING_SNAKE_CASE" return .SCREAMING_SNAKE, true;
    if text == "kebab-case" return .KEBAB, true;
    if text == "SCREAMING-KEBAB-CASE" return .SCREAMING_KEBAB, true;

    return .NONE, false;
}

is_lower_byte :: (c: u8) -> bool {
    return c >= #char "a" && c <= #char "z";
}

is_upper_byte :: (c: u8) -> bool {
    return c >= #char "A" && c <= #char "Z";
}

lower_byte :: (c: u8) -> u8 {
    return ifx is_upper_byte(c) then c + 32 else c;
}

upper_byte :: (c: u8) -> u8 {
    return ifx is_lower_byte(c) then c - 32 else c;
}

// Splits an identifier into words: at `_` and `-`, at a lowercase letter followed by an
// uppercase one, and before the last capital of an acronym (`HTTPServer` is `HTTP`, `Server`).
split_words :: (name: string) -> [..] string {
    words: [..] string;
    start := -1;

    for i: 0..name.count {
        c: u8 = 0;
        if i < name.count c = name[i];

        separator := i == name.count || c == #char "_" || c == #char "-";
        boundary := separator;

        if !boundary && start >= 0 && i > 0 {
            before := name[i - 1];

            if is_upper_byte(c) && (is_lower_byte(before) || (before >= #char "0" && before <= #char "9")) boundary = true;
            else if is_upper_byte(c) && is_upper_byte(before) && i + 1 < name.count && is_lower_byte(name[i + 1]) boundary = true;
        }

        if boundary && start >= 0 {
            array_add(*words, slice(name, start, i - start));
            start = -1;
        }

        if !separator && start < 0 start = i;
    }

    return words;
}

apply_rule :: (name: string, rule: Rename_Rule) -> string {
    if rule == .NONE return name;

    builder: String_Builder;

    if rule == .LOWERCASE || rule == .UPPERCASE {
        for name append(*builder, ifx rule == .LOWERCASE then lower_byte(it) else upper_byte(it));

        return builder_to_string(*builder,, temp);
    }

    for word, word_index: split_words(name) {
        if word_index > 0 {
            if rule == .SNAKE || rule == .SCREAMING_SNAKE append(*builder, #char "_");
            else if rule == .KEBAB || rule == .SCREAMING_KEBAB append(*builder, #char "-");
        }

        for c, i: word {
            upper := false;

            if rule == .SCREAMING_SNAKE || rule == .SCREAMING_KEBAB upper = true;
            else if i == 0 && (rule == .PASCAL || (rule == .CAMEL && word_index > 0)) upper = true;

            append(*builder, ifx upper then upper_byte(c) else lower_byte(c));
        }
    }

    return builder_to_string(*builder,, temp);
}

// ---- quoting ----

// `text` as a Jai string literal, for generated source.
//
// ```jai,ignore
// jai_quote("say \"hi\"\n")  // "say \"hi\"\n" with the quotes and newline escaped
// ```
jai_quote :: (text: string) -> string {
    builder: String_Builder;

    append(*builder, "\"");

    for text {
        if it == #char "\"" append(*builder, "\\\"");
        else if it == #char "\\" append(*builder, "\\\\");
        else if it == #char "\n" append(*builder, "\\n");
        else if it == #char "\r" append(*builder, "\\r");
        else if it == #char "\t" append(*builder, "\\t");
        else append(*builder, it);
    }

    append(*builder, "\"");

    return builder_to_string(*builder,, temp);
}

// ---- messages ----

// A type as a diagnostic names it: `an integer`, `the struct `Point``.
type_label :: (info: *Type_Info) -> string {
    if info.type == {
        case .INTEGER; return "an integer";
        case .FLOAT; return "a float";
        case .BOOL; return "a bool";
        case .STRING; return "a string";
        case .POINTER; return "a pointer";
        case .PROCEDURE; return "a procedure";
        case .STRUCT; return tprint("the struct `%`", (cast(*Type_Info_Struct) info).name);
        case .ENUM; return tprint("the enum `%`", (cast(*Type_Info_Enum) info).name);
        case .ARRAY; return "an array";
        case .ANY; return "`Any`";
        case; return "that type";
    }
}
