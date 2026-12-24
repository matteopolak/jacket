#scope_module

// Turns the text of a C comment into the Markdown of a Jai doc comment: `ge_comment_text`.
//
// One transform serves every header style. A line that starts with a Doxygen or docmaker tag (`\param`, `@return:`)
// becomes a list item, a `Returns` line or a labelled paragraph; the rest is prose. Inside prose, `\c word`, HTML tags
// and identifiers such as `SDL_Quit()` become Markdown, and a name the output binds becomes a doc link. The tables
// and examples are in docs/tools/bindings-comments.md.
//
// The tag a comment line starts with.
Comment_Tag :: enum u8 {
    UNKNOWN; // Not a tag: the line is text, and `@Name` in it is a reference.
    BRIEF;
    DETAILS;
    PARAM;
    RETURNS;
    RETVAL;
    THROWS;
    SEE;
    COPYDOC;
    LABEL; // A short paragraph that starts with a bold label.
    PAR;
    ITEM;
    CODE;
    VERBATIM;
    END_CODE;
    FIELD; // `@name: text` of a kernel-doc comment: a member or an argument.
    ENTRIES; // `@input:`, `@output:`, `@values:`: the lines below it are `name :: text` entries.
    DROP_LINE; // Names where the comment is, or closes a group: nothing a reader needs.
    FORMAT_ONLY; // `\htmlonly`: the lines up to its `\end` are for one output format.
    XREF; // `\xrefitem key "Heading" "List" text`.
    IMAGE; // `\image html file "caption"`.
    DROP_BLOCK; // File metadata, or the name of the declaration the comment is above: its paragraph goes.
}

// What a reader of the doc sees for `name`, the word after a backslash or an at sign, and the label of a `LABEL`.
ge_tag_class :: (name: string) -> Comment_Tag, string {
    if name == "brief" || name == "short" || name == "abstract" return .BRIEF, "";
    if name == "details" || name == "description" || name == "discussion" return .DETAILS, "";
    if name == "param" || name == "tparam" return .PARAM, "";
    if name == "return" || name == "returns" || name == "result" return .RETURNS, "";
    if name == "retval" return .RETVAL, "";
    if name == "throw" || name == "throws" || name == "exception" return .THROWS, "";
    if name == "sa" || name == "see" || name == "relates" return .SEE, "";
    if name == "copydoc" return .COPYDOC, "";
    if name == "note" || name == "remark" || name == "remarks" return .LABEL, "Note";
    if name == "attention" return .LABEL, "Attention";
    if name == "warning" return .LABEL, "Warning";
    if name == "deprecated" return .LABEL, "Deprecated";
    if name == "since" return .LABEL, "Since";
    if name == "threadsafety" return .LABEL, "Thread safety";
    if name == "todo" return .LABEL, "To do";
    if name == "bug" return .LABEL, "Bug";
    if name == "important" return .LABEL, "Important";
    if name == "invariant" return .LABEL, "Invariant";
    if name == "test" return .LABEL, "Test";
    if name == "pre" return .LABEL, "Precondition";
    if name == "post" return .LABEL, "Postcondition";
    if name == "par" return .PAR, "";
    if name == "li" || name == "arg" return .ITEM, "";
    if name == "code" return .CODE, "";
    if name == "verbatim" return .VERBATIM, "";
    if name == "endcode" || name == "endverbatim" || name == "enduml" || name == "enddot" || name == "endmsc" || name == "endmermaid" return .END_CODE, "";
    if name == "startuml" return .CODE, "plantuml";
    if name == "dot" return .CODE, "dot";
    if name == "msc" return .CODE, "msc";
    if name == "mermaid" return .CODE, "mermaid";
    if name == "htmlonly" || name == "latexonly" || name == "manonly" || name == "rtfonly" || name == "xmlonly" || name == "docbookonly" return .FORMAT_ONLY, "";
    if name == "xrefitem" return .XREF, "";
    if name == "image" return .IMAGE, "";
    if name == "input" || name == "output" || name == "inout" || name == "values" || name == "fields" return .ENTRIES, "";
    if name == "ingroup" || name == "addtogroup" || name == "cond" || name == "endcond" || name == "endinternal" return .DROP_LINE, "";
    if name == "parblock" || name == "endparblock" || name == "endif" || name == "internal" || name == "weakgroup" || name == "anchor" || name == "noop" return .DROP_LINE, "";
    if name == "hideinitializer" || name == "showinitializer" || name == "overload" || name == "nosubgrouping" || name == "callgraph" || name == "callergraph" || name == "hidecallgraph" || name == "hidecallergraph" return .DROP_LINE, "";
    if name == "public" || name == "private" || name == "protected" || name == "static" || name == "pure" || name == "publicsection" || name == "privatesection" || name == "protectedsection" || name == "showenumvalues" || name == "hideenumvalues" || name == "showinlinesource" || name == "hideinlinesource" || name == "showrefby" || name == "hiderefby" || name == "includegraph" || name == "hideincludegraph" || name == "includedbygraph" || name == "hideincludedbygraph" || name == "directorygraph" || name == "hidedirectorygraph" || name == "collaborationgraph" || name == "hidecollaborationgraph" || name == "inheritancegraph" || name == "hideinheritancegraph" || name == "groupgraph" || name == "hidegroupgraph" || name == "hidecallgraph" || name == "tableofcontents" return .DROP_LINE, "";
    // Commands that pull in text or a picture from another file; the file is not part of the output.
    if name == "snippet" || name == "snippetdoc" || name == "snippetlineno" || name == "include" || name == "includedoc" || name == "includelineno" || name == "dontinclude" || name == "skip" || name == "skipline" || name == "until" || name == "line" || name == "htmlinclude" || name == "verbinclude" || name == "latexinclude" || name == "rtfinclude" || name == "maninclude" || name == "docbookinclude" || name == "xmlinclude" || name == "dotfile" || name == "mscfile" || name == "diafile" || name == "plantumlfile" || name == "mermaidfile" return .DROP_LINE, "";
    if name == "relatesalso" || name == "memberof" || name == "qualifier" || name == "headerfile" || name == "addindex" || name == "showrefs" || name == "hiderefs" return .DROP_LINE, "";

    if name == "defgroup" || name == "file" || name == "author" || name == "date" || name == "copyright" || name == "version" return .DROP_BLOCK, "";
    if name == "fn" || name == "struct" || name == "typedef" || name == "enum" || name == "def" || name == "var" || name == "union" return .DROP_BLOCK, "";
    if name == "authors" || name == "namespace" || name == "interface" || name == "protocol" || name == "category" || name == "concept" || name == "package" || name == "property" || name == "example" || name == "mainpage" || name == "page" || name == "subsection" || name == "subsubsection" return .DROP_BLOCK, "";
    if name == "class" || name == "type" || name == "function" || name == "macro" || name == "section" || name == "title" || name == "order" return .DROP_BLOCK, "";

    return .UNKNOWN, "";
}

// The markers that mean a comment is a license or a copyright notice, which is not documentation.
ge_is_license_text :: (text: string) -> bool {
    lower := to_lower_copy(text);

    for phrase: string.["permission is hereby granted", "permission is granted to anyone", "all rights reserved", "redistribution and use in source", "this software is provided 'as-is'", "this program is free software", "copyright (c)", "the above copyright notice", "spdx-license-identifier", "under the apache license", "part of the llvm project"] {
        if contains(lower, phrase) return true;
    }

    return begins_with(trim(lower), "copyright");
}

// Whether `byte` can be part of a C identifier.
ge_is_identifier_byte :: (byte: u8) -> bool {
    return is_alpha(byte) || is_digit(byte) || byte == #char "_";
}

// Whether the output writes `declaration`, a type, a procedure or a constant a doc can link to.
ge_is_linkable :: (declaration: *Declaration) -> bool {
    kind := declaration.kind;

    if (declaration.decl_flags & .OMIT_FROM_OUTPUT) != 0 return false;

    tables := cast(*Procedure_Tables) gp_current_generator().procedure_tables;

    if tables && pt_holds(tables, declaration) return false;
    if kind == .MACRO_DEFINITION return declaration.macro_value_result == .KEEP;

    return kind == .FUNCTION || kind == .STRUCT || kind == .ENUM || kind == .TYPEDEF;
}

// The output name of the type, procedure or macro the header calls `name`, or an empty string when the output binds
// none. An enum value is written as code: a file written for one system names values another system's does not.
ge_link_name :: (name: string) -> string {
    generator := gp_current_generator();
    if !generator || !name.count return "";

    for list: ([] *Declaration).[generator.global_scope.members, generator.declarations_for_global_scope] {
        for declaration: list {
            if declaration.name != name || name == generator.comment_subject || !ge_is_linkable(declaration) continue;

            // The doc of an enum's value does not find a macro by its name, so a macro is written as code there.
            if generator.comment_enum && declaration.kind == .MACRO_DEFINITION continue;

            return ifx declaration.output_name.count then declaration.output_name else declaration.name;
        }
    }

    return "";
}

// A reference to `name` as the doc shows it: a link when the output binds it, otherwise code. `written` is how the
// header spelled it, with the `()` of a call.
ge_reference :: (name: string, written: string) -> string {
    target := ge_link_name(name);
    if target.count return tprint("[%]", target);

    return tprint("`%`", written);
}

// Whether the identifier at `text[start]` is the name of a C thing and not a word of the prose: it has an underscore
// or a call's parentheses.
ge_is_code_word :: (word: string, parens: bool) -> bool {
    if parens return true;
    if word.count < 3 return false;

    for 1..word.count - 2 if word[it] == #char "_" return true;

    return false;
}

// Whether `word` looks like a CamelCase name (`ImGuiIO`, `WGPUDevice`), which is linked when bound and left as it is otherwise.
ge_is_camel_word :: (word: string) -> bool {
    upper, lower := 0;

    for byte: word {
        if byte >= #char "A" && byte <= #char "Z" upper += 1;
        else if byte >= #char "a" && byte <= #char "z" lower += 1;
        else if !is_digit(byte) return false;
    }

    return upper >= 2 && lower >= 1 && word.count >= 4 && word[0] >= #char "A" && word[0] <= #char "Z";
}

// Whether `byte` ends a word of prose, so punctuation after a word is not part of its name.
ge_is_word_end :: (byte: u8) -> bool {
    return byte == #char "." || byte == #char "," || byte == #char ";" || byte == #char ":" || byte == #char "!" || byte == #char "?" || byte == #char ")";
}

// The word after `\c` and its kind: up to the first space, without the sentence punctuation that ends it.
ge_command_word :: (text: string, start: int) -> string, int {
    end := start;
    while end < text.count && text[end] != #char " " && text[end] != #char "\t" end += 1;

    // A `)` that closes nothing in the word ends it: `(\ref Name)0`.
    depth := 0;

    for start..end - 1 {
        if text[it] == #char "(" depth += 1;
        else if text[it] == #char ")" {
            if depth == 0 {
                end = it;
                break;
            }

            depth -= 1;
        }
    }

    word_end := end;
    while word_end > start && ge_is_word_end(text[word_end - 1]) && !(text[word_end - 1] == #char ")" && contains(slice(text, start, word_end - start), "(")) word_end -= 1;

    return slice(text, start, word_end - start), word_end;
}

// Whether the text in `builder` ends with a space, or is empty.
builder_ends_with_space :: (builder: *String_Builder) -> bool {
    text := builder_to_string(builder, do_reset = false);
    defer free(text);

    return !text.count || text[text.count - 1] == #char " ";
}

// Writes the Markdown for `\c`, `@ref` and the like to `builder`. Returns the index after the command and its word, and
// whether it was one. A reference with its word on the next line, where it is a word of the sentence, is dropped.
ge_command :: (builder: *String_Builder, name: string, text: string, from: int) -> int, bool {
    if name == "emoji" || name == "cite" {
        start := from;
        while start < text.count && (text[start] == #char " " || text[start] == #char "\t") start += 1;

        word, end := ge_command_word(text, start);
        if !word.count return from, true;

        if name == "emoji" print_to_builder(builder, ":%:", trim(word, ":"));
        else print_to_builder(builder, "`%`", word);

        return end, true;
    }

    if name == "c" || name == "p" || name == "a" || name == "e" || name == "em" || name == "b" || name == "ref" || name == "copydoc" || name == "copybrief" || name == "copydetails" {
        start := from;
        while start < text.count && (text[start] == #char " " || text[start] == #char "\t") start += 1;

        word, end := ge_command_word(text, start);
        if !word.count return from, name == "ref" || name == "copydoc" || name == "copybrief" || name == "copydetails";

        if name == "e" || name == "em" print_to_builder(builder, "*%*", word);
        else if name == "b" print_to_builder(builder, "**%**", word);
        else if name == "ref" {
            // `\ref name "title"` shows the title; the doc names the thing.
            bare := ifx ends_with(word, "()") then slice(word, 0, word.count - 2) else word;
            reference := ge_reference(bare, word);

            // `\ref name "title"`: the reader sees the title, and the link follows it.
            title, after_title := ge_quoted(slice(text, end, text.count - end));

            if title.count && after_title.count < text.count - end && begins_with(trim_left(slice(text, end, text.count - end)), "\"") {
                append(builder, title);
                if begins_with(reference, "[") print_to_builder(builder, " (%)", reference);

                return text.count - after_title.count, true;
            }

            append(builder, reference);
        } else if name == "copydoc" || name == "copybrief" || name == "copydetails" {
            bare := ifx ends_with(word, "()") then slice(word, 0, word.count - 2) else word;

            // Alone at the start of a line (after a quote's mark) it is a sentence of its own.
            alone := trim(slice(text, 0, from - 1 - name.count));
            alone_sentence := !alone.count || alone == ">";

            if alone_sentence append(builder, "See ");

            append(builder, ge_reference(bare, word));

            if alone_sentence append(builder, ".");
        } else print_to_builder(builder, "`%`", word);

        return end, true;
    }

    return from, false;
}

// The HTML tag at `text[at]`, as the Markdown that stands for it, and the index after the tag: `<b>` is `**`, `<br>` is a space.
ge_html_tag :: (text: string, at: int) -> string, int {
    close := find_index_from_left(text, #char ">", at);
    if close < 0 || close - at > 12 return "", at;

    tag := to_lower_copy(slice(text, at + 1, close - at - 1));
    tag = trim(tag);

    if tag == "b" || tag == "/b" || tag == "strong" || tag == "/strong" return "**", close + 1;
    if tag == "i" || tag == "/i" || tag == "em" || tag == "/em" return "*", close + 1;
    if tag == "tt" || tag == "/tt" || tag == "code" || tag == "/code" return "`", close + 1;
    if tag == "br" || tag == "br/" || tag == "br /" return " ", close + 1;
    if tag == "p" || tag == "/p" return "", close + 1;

    return "", at;
}

// `[text](@ref name)` at `text[at]`: the text, the name, and where it ends; `at` itself when it is not one.
ge_ref_link :: (text: string, at: int) -> string, string, int {
    close := at + 1;
    while close < text.count && text[close] != #char "]" && text[close] != #char "\n" close += 1;

    if close + 6 >= text.count || text[close] != #char "]" || text[close + 1] != #char "(" return "", "", at;

    marker := close + 2;
    if text[marker] != #char "@" && text[marker] != #char "\\" return "", "", at;
    if !begins_with(slice(text, marker + 1, text.count - marker - 1), "ref ") return "", "", at;

    start := marker + 5;
    end := start;

    while end < text.count && ge_is_identifier_byte(text[end]) end += 1;

    if end == start || end >= text.count || text[end] != #char ")" return "", "", at;

    return slice(text, at + 1, close - at - 1), slice(text, start, end - start), end + 1;
}

// `[text](target)` at `text[at]` whose target is a name or an anchor, not an address: the text, and the index after the
// link; `at` itself for anything else.
ge_wiki_link :: (text: string, at: int) -> string, int {
    close := find_index_from_left(text, #char "]", at);

    if close < 0 || close + 2 >= text.count || text[close + 1] != #char "(" return "", at;

    end := find_index_from_left(text, #char ")", close + 2);
    if end < 0 return "", at;

    target := slice(text, close + 2, end - close - 2);
    if !target.count || contains(target, " ") || contains(target, "://") || begins_with(target, "mailto:") || begins_with(target, "@") || begins_with(target, "\\") || begins_with(target, "?") return "", at;

    if !is_alpha(target[0]) && target[0] != #char "#" return "", at;

    return slice(text, at + 1, close - at - 1), end + 1;
}

// A bracketed note, `[Internal]`, or a shader attribute, `[[stage_in]]`, at `text[at]`: in a header it is not a link, so
// it is written as code. Returns the code and the index after it, or an empty string.
ge_bracketed_note :: (text: string, at: int) -> string, int {
    if text[at] != #char "[" return "", at;

    if at + 1 < text.count && text[at + 1] == #char "[" {
        end := at + 2;
        while end < text.count && (ge_is_identifier_byte(text[end]) || text[end] == #char "(" || text[end] == #char ")" || text[end] == #char "," || text[end] == #char " ") end += 1;

        if end + 1 < text.count && text[end] == #char "]" && text[end + 1] == #char "]" && end > at + 2 return tprint("`%`", slice(text, at, end + 2 - at)), end + 2;

        return "", at;
    }

    if at + 1 >= text.count || text[at + 1] < #char "A" || text[at + 1] > #char "Z" return "", at;

    end := at + 1;
    while end < text.count && (ge_is_identifier_byte(text[end]) || (text[end] == #char " " && end + 1 < text.count && text[end + 1] != #char "]")) end += 1;

    if end >= text.count || text[end] != #char "]" return "", at;

    after := ifx end + 1 < text.count then text[end + 1] else #char " ";
    before := ifx at > 0 then text[at - 1] else #char " ";

    if after == #char "(" || after == #char ":" || after == #char "[" || ge_is_identifier_byte(after) return "", at;
    if ge_is_identifier_byte(before) || before == #char "[" || before == #char "`" return "", at;

    return tprint("`%`", slice(text, at, end + 1 - at)), end + 1;
}

// Whether a command or a docmaker reference may start at `text[at]`: after a space, a parenthesis or a quote.
ge_at_command_start :: (text: string, at: int) -> bool {
    if at == 0 return true;

    previous := text[at - 1];

    return previous == #char " " || previous == #char "(" || previous == #char "\t" || previous == #char "\"";
}

// Whether a word is before `text[at]` on its line, so a tag there is part of the sentence.
ge_has_text_before :: (text: string, at: int) -> bool {
    for 0..at - 1 {
        if text[it] != #char " " && text[it] != #char "\t" return true;
    }

    return false;
}

// A backslash or an at sign at `text[at]`: an escaped character, a command such as `\c word` or a docmaker reference
// such as `@FT_Done_Face`, written to `builder`. Returns the index after what it wrote, or `at` when it is plain text.
ge_inline_escape :: (builder: *String_Builder, text: string, at: int) -> int {
    byte := text[at];
    next := ifx at + 1 < text.count then text[at + 1] else #char " ";

    if byte == #char "\\" && (next == #char "\\" || next == #char "@" || next == #char "<" || next == #char ">" || next == #char "&" || next == #char "#" || next == #char "%" || next == #char "\"") {
        append(builder, next);

        return at + 2;
    }

    // Doxygen's other escapes: `\$` and `\|`.
    if byte == #char "\\" && (next == #char "$" || next == #char "|") {
        append(builder, next);

        return at + 2;
    }

    // A formula, `\f$ x^2 \f$`, `\f[ x \f]` or `\f( x \f)`, is code.
    if next == #char "f" && at + 2 < text.count && ge_at_command_start(text, at) {
        opener := text[at + 2];
        closer := ifx opener == #char "$" then "\\f$" else ifx opener == #char "[" then "\\f]" else ifx opener == #char "(" then "\\f)" else "";

        if closer.count {
            close := find_index_from_left(text, closer, at + 3);

            if close > 0 {
                print_to_builder(builder, "`%`", trim(slice(text, at + 3, close - at - 3)));

                return close + 3;
            }
        }
    }

    if !is_alpha(next) || !ge_at_command_start(text, at) return at;

    end := at + 1;
    while end < text.count && ge_is_identifier_byte(text[end]) end += 1;

    name := slice(text, at + 1, end - at - 1);

    // `\n` is a line break; the text is wrapped to the width, so it is a space.
    if byte == #char "\\" && name == "n" {
        if !builder_ends_with_space(builder) append(builder, " ");

        while end < text.count && text[end] == #char " " end += 1;

        return end;
    }

    // `\link Name text \endlink` names the thing, and the text is dropped.
    if name == "link" {
        link_end := find_index_from_left(text, "endlink", end);

        if link_end > end {
            word, _ := ge_split_word(trim(slice(text, end, link_end - end - 1)));
            bare := ifx ends_with(word, "()") then slice(word, 0, word.count - 2) else word;

            append(builder, ge_reference(bare, word));

            return link_end + "endlink".count;
        }
    }

    after, handled := ge_command(builder, name, text, end);

    if handled return after;

    // `@FT_Done_Face` in a docmaker comment names a thing; a `\name` that is no command stays as it is.
    class, _ := ge_tag_class(name);

    // A tag in the middle of a sentence is a word of it: `will @return a pointer`.
    if class != .UNKNOWN && class != .DROP_LINE && class != .DROP_BLOCK && at > 0 && ge_has_text_before(text, at) {
        append(builder, name);

        return end;
    }

    // A docmaker reference is a name with an underscore or a capital: `@FT_Done_Face`. `@mystery` is text.
    reference := name.count > 1 && (contains(name, "_") || (name[0] >= #char "A" && name[0] <= #char "Z"));

    if byte == #char "@" && class == .UNKNOWN && reference {
        tail := end;
        if tail + 1 < text.count && text[tail] == #char "(" && text[tail + 1] == #char ")" tail += 2;

        append(builder, ge_reference(name, slice(text, at + 1, tail - at - 1)));

        return tail;
    }

    return at;
}

// A word of the prose at `text[at]` that is a C name, written as a link when the output binds it and as code
// otherwise; any other word is written as it is. Returns the index after the word.
ge_inline_word :: (builder: *String_Builder, text: string, at: int) -> int {
    end := at;
    while end < text.count && ge_is_identifier_byte(text[end]) end += 1;

    // `ACRN_IOREQ_DIR_*` names a family: the star is part of it.
    if end < text.count && text[end] == #char "*" && text[end - 1] == #char "_" end += 1;

    word := slice(text, at, end - at);
    parens := end + 1 < text.count && text[end] == #char "(" && text[end + 1] == #char ")";
    after := ifx parens then end + 2 else end;
    next := ifx after < text.count then text[after] else #char " ";

    // A file name, a path or an address is not an identifier.
    is_file := next == #char "/" || (next == #char "." && after + 1 < text.count && is_alpha(text[after + 1])) || (next == #char ":" && after + 2 < text.count && text[after + 1] == #char "/");

    // A hyphenated word (`ISO_IEC_23008-3`) or one joined to a non-ASCII character is a name of its own.
    if next >= 128 || (!parens && next == #char "-" && after + 1 < text.count && (is_alpha(text[after + 1]) || is_digit(text[after + 1]))) is_file = true;

    if is_file || !(ge_is_code_word(word, parens) || ge_is_camel_word(word)) {
        append(builder, word);

        return end;
    }

    target := ge_link_name(word);

    // A link followed by `(` would read as a Markdown link: the call is code, closing paren included.
    if target.count && next == #char "(" && !parens {
        close := after + 1;
        while close < text.count && text[close] != #char ")" && text[close] != #char "(" close += 1;

        call_end := ifx close < text.count && text[close] == #char ")" then close + 1 else after;

        print_to_builder(builder, "`%`", slice(text, at, call_end - at));

        return call_end;
    }

    if target.count {
        print_to_builder(builder, "[%]", target);

        return after;
    }

    if ge_is_code_word(word, parens) {
        print_to_builder(builder, "`%`", slice(text, at, after - at));

        return after;
    }

    append(builder, word);

    return end;
}

// An HTML tag or entity, a `{@link x}`, a `[text](@ref name)` link or a bracketed note at `text[at]`, written to `builder`. Returns the index
// after it, or `at` when `text[at]` starts none of them.
ge_inline_bracket :: (builder: *String_Builder, text: string, at: int) -> int {
    if text[at] == #char "{" return ge_inline_javadoc(builder, text, at);

    if text[at] == #char "&" {
        decoded, after := ge_entity(text, at);

        if after != at append(builder, decoded);

        return after;
    }

    if text[at] == #char "<" {
        anchor := ge_inline_anchor(builder, text, at);
        if anchor != at return anchor;

        markdown, after := ge_html_tag(text, at);

        if after != at {
            append(builder, markdown);

            return after;
        }
    }

    if text[at] != #char "[" return at;

    // `[text](@ref name)` is the text and the name, since the output has no `@ref` target.
    shown, name_of_ref, after_ref := ge_ref_link(text, at);

    if after_ref != at {
        append(builder, shown);
        append(builder, " (");
        append(builder, ge_reference(name_of_ref, name_of_ref));
        append(builder, ")");

        return after_ref;
    }

    // `[text](Page#anchor)` names a page of the library's wiki, which the output has no file for: the text stays.
    label, wiki_after := ge_wiki_link(text, at);

    if wiki_after != at {
        append(builder, ge_inline_markup(label));

        return wiki_after;
    }

    code, after := ge_bracketed_note(text, at);

    if after != at {
        append(builder, code);

        return after;
    }

    // `[ x]` is no link: its bracket is escaped so a doc reader does not look for a target.
    close := find_index_from_left(text, #char "]", at);

    if close > at + 1 && (text[at + 1] == #char " " || text[close - 1] == #char " ") {
        append(builder, "\\[");

        return at + 1;
    }

    return at;
}

// Whether a word may start at `text[at]`: what is before it is not part of an identifier, a path, an option or a markup.
ge_at_word_start :: (text: string, at: int) -> bool {
    if at == 0 return true;

    previous := text[at - 1];

    return !ge_is_identifier_byte(previous) && previous != #char "/" && previous != #char "." && previous != #char "%" && previous != #char "$" && previous != #char "#" && previous != #char "<" && previous != #char "=" && previous != #char "[" && previous != #char "-";
}

// `text`, one line of prose, with Doxygen commands, HTML tags, notes in brackets and C identifiers turned into Markdown.
// The result is in temporary storage.
ge_inline_markup :: (text: string) -> string {
    push_allocator(temp);

    // A space inside a code tag is outside the code: `<code>== </code>x` is `==` and then `x`.
    text := replace(replace(replace(text, "<code> ", " <code>"), " </code>", "</code> "), " </tt>", "</tt> ");

    builder: String_Builder;
    in_code := false;
    i := 0;

    while i < text.count {
        byte := text[i];

        // GNU's quotes, `name', close with an apostrophe: that is a span of code.
        if byte == #char "`" && !in_code {
            apostrophe := find_index_from_left(text, #char "'", i + 1);
            closing := find_index_from_left(text, #char "`", i + 1);
            word_end := apostrophe + 1 >= text.count || !is_alpha(text[apostrophe + 1]);

            if apostrophe > i + 1 && word_end && (closing < 0 || apostrophe < closing) {
                print_to_builder(*builder, "`%`", slice(text, i + 1, apostrophe - i - 1));
                i = apostrophe + 1;
                continue;
            }
        }

        if byte == #char "`" in_code = !in_code;

        after := i;

        if !in_code && (byte == #char "\\" || byte == #char "@") after = ge_inline_escape(*builder, text, i);
        if !in_code && after == i after = ge_inline_bracket(*builder, text, i);
        if !in_code && after == i && ge_at_word_start(text, i) && (is_alpha(byte) || byte == #char "_") after = ge_inline_word(*builder, text, i);

        if after == i {
            append(*builder, byte);
            after = i + 1;
        }

        i = after;
    }

    return builder_to_string(*builder);
}

// What `ge_comment_text` has written so far, and which block it is inside.
Comment_State :: struct {
    output: String_Builder;
    paragraph: String_Builder; // The words of the block being written; `ge_comment_paragraph` wraps and writes them.
    see: String_Builder; // The `See also` references of the run of `\sa` lines that is open.
    see_count: int;
    see_plain: bool; // A `\sa` that has words in it.
    width: int;
    code: bool; // Inside `\code` ... `\endcode`.
    fenced: bool; // Inside a block indented four spaces, which Markdown reads as code.
    in_list: bool; // The last block was a list item, so the next item follows without an empty line.
    skipping: bool; // The rest of a paragraph of file metadata.
    in_table: bool; // The last lines were rows of a Markdown table.
    fence_threshold: int; // The spaces a line needs to stay in the indented block that is open: four, or what a colon's example has.
    fence_strip: int; // The spaces the lines of that block have in common, which the fence does not keep.
    code_indent: int; // The spaces `\code` ... `\endcode` lines have in common, which the fence does not keep.
    format_only: bool; // Inside `\htmlonly` and the like: lines for one output format, which are dropped.
    entries: string; // After `@input:` and the like: "", "output" or "in and output".
    pending: string; // Written in front of the next text, when its tag had none.
    heading: bool; // The next text starts a paragraph below a title (`\par`).
}

// Writes the paragraph in progress.
ge_cs_flush :: (state: *Comment_State) {
    ge_comment_paragraph(*state.output, *state.paragraph, state.width);
}

// Writes the `See also` line of the `\sa` run that is open.
ge_cs_end_see :: (state: *Comment_State) {
    if !state.see_count return;

    ge_cs_flush(state);
    ge_comment_break(*state.output);
    append(*state.paragraph, "See also: ");
    append(*state.paragraph, builder_to_string(*state.see));
    ge_cs_flush(state);
    state.see_count = 0;
    state.see_plain = false;
    state.in_list = false;
}

// Starts a block with `text`; a list item follows another one with no empty line.
ge_cs_start :: (state: *Comment_State, text: string, item := false) {
    ge_cs_flush(state);
    state.in_table = false;
    if !(item && state.in_list) ge_comment_break(*state.output);

    state.in_list = item;
    append(*state.paragraph, text);
}

// `text` split at its first word: the word, and what is after it.
ge_split_word :: (text: string) -> string, string {
    end := 0;
    while end < text.count && text[end] != #char " " && text[end] != #char "\t" end += 1;

    return slice(text, 0, end), trim_left(slice(text, end, text.count - end));
}

// Adds each name of `\sa a, b c` to the `See also` line, as a link or as code. A `\sa` with words in it is kept as
// the sentence it is, with its names marked up as in any other text.
ge_cs_see :: (state: *Comment_State, rest: string) {
    words := split(replace(rest, ",", " "), " ");

    defer array_free(words);
    all_names := true;

    for word: words {
        if !word.count continue;

        bare := ifx ends_with(word, "()") then slice(word, 0, word.count - 2) else word;
        if bare.count && bare[0] == #char "#" bare = slice(bare, 1, bare.count - 1);

        known := bare.count > 0 && (ge_link_name(bare).count > 0 || ge_is_code_word(bare, ends_with(word, "()")) || ge_is_camel_word(bare) || contains(bare, "::"));
        for byte: bare if !ge_is_identifier_byte(byte) && byte != #char ":" && byte != #char "." known = false;

        if !known all_names = false;
    }

    // One word is a name whatever it looks like: `\sa other`.
    if words.count == 1 all_names = true;

    if state.see_count append(*state.see, ", ");

    if !all_names {
        state.see_plain = true;
        append(*state.see, ge_inline_markup(rest));
        state.see_count += 1;
        return;
    }

    first := true;

    for word: words {
        if !word.count continue;

        bare := ifx ends_with(word, "()") then slice(word, 0, word.count - 2) else word;
        if bare[0] == #char "#" bare = slice(bare, 1, bare.count - 1);

        if !first append(*state.see, ", ");

        append(*state.see, ge_reference(bare, word));
        first = false;
    }

    state.see_count += 1;
}

// The language of the fence `\code{.cpp}` opens, from what follows the tag.
ge_code_language :: (rest: string, fallback: string) -> string {
    if !begins_with(rest, "{.") return fallback;

    close := find_index_from_left(rest, #char "}");
    if close < 3 return fallback;

    language := slice(rest, 2, close - 2);
    if equal_nocase(language, "py") return "python";

    for CODE_LANGUAGES if equal_nocase(language, it) return it;

    return fallback;
}

// The fence languages Doxygen files name that Markdown renderers know by the same name.
CODE_LANGUAGES :: string.["c", "cpp", "cs", "java", "js", "json", "xml", "sh", "bash", "python", "glsl", "hlsl", "asm", "yaml", "rust", "objc"];

// The opening of the fence at `bodies[index]`, which names no language: `c` when the lines in it read as C, else `text`.
ge_fence_opening :: (bodies: [] string, index: int) -> string {
    for index + 1..bodies.count - 1 {
        text := trim(bodies[it]);

        if begins_with(text, "```") break;
        if ends_with(text, ";") || ends_with(text, "{") || ends_with(text, "}") || begins_with(text, "#") || begins_with(text, "//") return "```c";
    }

    return "```text";
}

// What the lines of `bodies` from `from`, up to the first one that is not indented, are: `c` when a line ends a
// statement or a block or includes a header, `text` when they are laid out in columns or a box, and an empty string
// when they are sentences, as the paragraphs under the entries of a docmaker comment are.
ge_indented_run_language :: (bodies: [] string, from: int, threshold := 4) -> string {
    layout := false;

    for from..bodies.count - 1 {
        body := bodies[it];
        text := trim(body);

        if !text.count continue;
        if ge_leading_spaces(body) < threshold && !begins_with(body, "\t") break;

        if ends_with(text, ";") || ends_with(text, "{") || ends_with(text, "}") || ends_with(text, ")") || begins_with(text, "#") || begins_with(text, "//") return "c";

        if contains(text, "  ") || contains(text, "|") || contains(text, "--") || contains(text, "==") || contains(text, "+-") layout = true;
    }

    return ifx layout then "text" else "";
}

// The spaces `text` starts with.
ge_leading_spaces :: (text: string) -> int {
    count := 0;
    while count < text.count && text[count] == #char " " count += 1;

    return count;
}

// Whether `text` is a row of a Markdown table: `| a | b |`.
ge_is_table_row :: (text: string) -> bool {
    return text.count >= 3 && text[0] == #char "|" && text[text.count - 1] == #char "|";
}

// Whether `text` is a Markdown heading: one to six `#`, a space and a title.
ge_is_heading :: (text: string) -> bool {
    hashes := 0;
    while hashes < text.count && text[hashes] == #char "#" hashes += 1;

    return hashes >= 1 && hashes <= 6 && hashes + 1 < text.count && text[hashes] == #char " " && trim(slice(text, hashes, text.count - hashes)).count > 0;
}

// `<h2>Title</h2>`, a line of HTML that is a heading, as `## Title`; any other line as it is.
ge_html_heading :: (line: string) -> string {
    text := trim(line);

    if text.count < 9 || text[0] != #char "<" || text[1] != #char "h" || !is_digit(text[2]) || text[3] != #char ">" return line;

    level := text[2] - #char "0";
    closing := tprint("</h%>", level);

    if level < 1 || level > 6 || !ends_with(text, closing) return line;

    return tprint("% %", slice("######", 0, level), trim(slice(text, 4, text.count - 4 - closing.count)));
}

// Whether `text` starts a list item: `- text` or `1. text`.
ge_is_list_marker :: (text: string) -> bool {
    return begins_with(text, "- ") || ge_numbered_marker(text) > 0;
}

// Whether `text` starts a numbered list item (`1. `), and how long its marker is.
ge_numbered_marker :: (text: string) -> int {
    end := 0;
    while end < text.count && is_digit(text[end]) end += 1;

    if end > 0 && end < 4 && end + 1 < text.count && text[end] == #char "." && text[end + 1] == #char " " return end + 2;

    return 0;
}

// The indentation a wrapped line of the block that starts with `text` gets: under a list item's text, or behind a quote's mark.
ge_hanging :: (text: string) -> string {
    if begins_with(text, "- ") return "  ";
    if begins_with(text, "> ") return "> ";

    marker := ge_numbered_marker(text);
    if marker return slice("     ", 0, marker);

    return "";
}

// Whether `text` starts a labelled paragraph written as plain words (`Note : text`, `Warning: text`, `Note 2 :`): the
// label as it is shown, and the text after the colon.
ge_plain_label :: (text: string) -> string, string, bool {
    // A to-do line as Google writes it, a name in parentheses after the word, and the same word with a plain colon.
    for marker: string.["TODO", "FIXME"] {
        if !begins_with(text, marker) continue;

        pos := marker.count;
        who := "";

        if pos < text.count && text[pos] == #char "(" {
            close := find_index_from_left(text, #char ")", pos);
            if close < 0 return "", "", false;

            who = slice(text, pos + 1, close - pos - 1);
            pos = close + 1;
        }

        if pos >= text.count || text[pos] != #char ":" || (pos + 1 < text.count && text[pos + 1] == #char ":") return "", "", false;

        label := ifx marker == "TODO" then "To do" else "Fix";

        return ifx who.count then tprint("% (%)", label, who) else label, trim_left(slice(text, pos + 1, text.count - pos - 1)), true;
    }

    end := 0;
    while end < text.count && is_alpha(text[end]) end += 1;

    word := to_lower_copy(slice(text, 0, end));

    defer free(word);

    if !(word == "note" || word == "notes" || word == "warning" || word == "warnings" || word == "important" || word == "caution" || word == "attention" || word == "deprecated") return "", "", false;

    pos := end;
    while pos < text.count && text[pos] == #char " " pos += 1;

    digits := pos;
    while digits < text.count && is_digit(text[digits]) digits += 1;

    label_end := ifx digits > pos then digits else end;
    colon := label_end;

    while colon < text.count && text[colon] == #char " " colon += 1;

    if colon >= text.count || text[colon] != #char ":" || (colon + 1 < text.count && text[colon + 1] == #char ":") return "", "", false;

    label: String_Builder;

    first := text[0];

    if first >= #char "a" && first <= #char "z" first -= 32;

    append(*label, first);
    append(*label, slice(word, 1, word.count - 1));
    append(*label, slice(text, end, label_end - end));

    return builder_to_string(*label), trim_left(slice(text, colon + 1, text.count - colon - 1)), true;
}

// Whether `byte` is an uppercase letter or a digit.
ge_is_capital_or_digit :: (byte: u8) -> bool {
    return (byte >= #char "A" && byte <= #char "Z") || is_digit(byte);
}

// Whether `text` is an entry of a list written as `name : text`, which headers indent under a paragraph (LZ4 does):
// the name, and the text after the colon.
ge_entry_line :: (text: string) -> string, string, bool {
    start := ifx begins_with(text, "*") then 1 else 0;
    if start >= text.count return "", "", false;

    end := start;

    while end < text.count && ge_is_identifier_byte(text[end]) end += 1;

    // A name of up to three capitalized words (`Mac OS X`, `Non-Carbon CFM`) is one entry name too.
    for 1..2 {
        next := end;
        while next < text.count && (text[next] == #char " " || text[next] == #char "-") next += 1;

        if next == end || next >= text.count || !ge_is_capital_or_digit(text[next]) || !ge_is_capital_or_digit(text[start]) break;

        word_end := next;
        while word_end < text.count && ge_is_identifier_byte(text[word_end]) word_end += 1;

        end = word_end;
    }

    if end == start || end - start > 40 return "", "", false;

    pos := end;
    while pos < text.count && text[pos] == #char " " pos += 1;

    if pos >= text.count || text[pos] != #char ":" || (pos + 1 < text.count && (text[pos + 1] == #char ":" || text[pos + 1] == #char "/")) return "", "", false;

    return slice(text, 0, end), trim_left(slice(text, pos + 1, text.count - pos - 1)), true;
}

// The text of a C comment as Markdown wrapped at `width`. With `blocks` off the comment is one line written after
// a declaration, so indentation inside it is spacing, not a code block, and no line is a tag.
ge_comment_text :: (raw: string, width: int, blocks := true) -> string {
    mark := get_temporary_storage_mark();
    result: string;

    {
        push_allocator(temp);
        result = ge_comment_markdown(raw, width, blocks);
    }

    final := copy_string(result);

    set_temporary_storage_mark(mark);

    return final;
}

// The lines of the comment `raw` without their markers, or none when it is a license or a copyright notice. A line that
// only names the declaration (`LZ4_compress_default() :`) says nothing the declaration doesn't, so it is emptied.
ge_comment_bodies :: (raw: string) -> [] string {
    normalized: String_Builder;
    unix := replace(raw, "\r\n", "\n");
    canonical := replace(unix, "\r", "\n");
    lines := split(canonical, "\n");

    for line: lines {
        append(*normalized, ge_comment_body(line));
        append(*normalized, "\n");
    }

    clean := builder_to_string(*normalized);

    // Entities that stand for more than one byte, as pairs of the entity and its text.
    pairs := string.["&copy;", "©", "&reg;", "®", "&trade;", "™", "&hellip;", "…", "&ndash;", "–", "&mdash;", "—"];

    for 0..pairs.count / 2 - 1 clean = replace(clean, pairs[it * 2], pairs[it * 2 + 1]);

    // Licenses and copyright notices are not documentation.
    if ge_is_license_text(clean) return .[];

    bodies := split(trim(clean, "\r\n"), "\n");

    ge_open_comment_box(bodies);

    for *bodies if ge_names_the_declaration(trim(it.*)) it.* = "";

    // Lists and `<pre>` blocks of HTML are lines of Markdown from here on; a link split over two lines is one line.
    blocks := split(ge_html_blocks(join(..bodies, separator = "\n")), "\n");
    for *blocks it.* = ge_html_heading(it.*);

    return ge_join_open_tags(blocks);
}

// Whether `text` is only the name of a C thing and a colon (`LZ4_compress_default() :`).
ge_names_the_declaration :: (text: string) -> bool {
    if !text.count || !ends_with(text, ":") return false;

    title := trim(slice(text, 0, text.count - 1));
    parens := ends_with(title, "()");

    if parens title = slice(title, 0, title.count - 2);

    // Only a name of C: a line such as `Returns:` is text.
    if !title.count || !(parens || contains(title, "_")) return false;

    for byte: title if !ge_is_identifier_byte(byte) return false;

    return true;
}

// The tag at the start of a line of a comment, and what follows it.
Comment_Line :: struct {
    tagged: bool;
    tag: Comment_Tag;
    label: string; // The label of a `LABEL`, or the name of a `FIELD`.
    name: string; // The word after the tag character.
    rest: string; // The text after the tag.
}

// `text` read as a tagged line: `\param x the value`, `@return: the count`, `@mode: how it is opened`.
ge_parse_tag :: (text: string, blocks: bool) -> Comment_Line {
    line: Comment_Line;

    if !blocks || text.count < 2 || (text[0] != #char "@" && text[0] != #char "\\") return line;

    end := 1;
    if text[1] == #char "{" || text[1] == #char "}" end = 2;
    else while end < text.count && ge_is_identifier_byte(text[end]) end += 1;

    line.name = to_lower_copy(slice(text, 1, end - 1));
    line.tag, line.label = ge_tag_class(line.name);

    // A name that no tag claims, with a colon straight after it, is an entry: `@mode: how it is opened`.
    colon := end;
    while colon < text.count && text[colon] == #char " " colon += 1;

    if line.tag == .UNKNOWN && end > 1 && colon < text.count && text[colon] == #char ":" && !(colon + 1 < text.count && text[colon + 1] == #char ":") {
        line.tag = .FIELD;
        line.label = slice(text, 1, end - 1);
        end = colon + 1;
    }

    is_group := line.name == "{" || line.name == "}";

    // `\name Title` names a group of declarations; `@name: text` is an entry.
    if line.name == "name" && line.tag == .UNKNOWN line.tag = .DROP_LINE;

    line.tagged = line.tag != .UNKNOWN || is_group;
    if is_group line.tag = .DROP_LINE;

    line.rest = trim_left(slice(text, end, text.count - end));

    // A docmaker tag ends in a colon, and LZ4 puts one after a space.
    if begins_with(line.rest, ":") line.rest = trim_left(slice(line.rest, 1, line.rest.count - 1));

    return line;
}

// Whether `text` is `\endcode`, `\enduml` or another command that closes a block of code.
ge_is_end_command :: (text: string) -> bool {
    if text.count < 5 || (text[0] != #char "\\" && text[0] != #char "@") return false;

    word, _ := ge_split_word(slice(text, 1, text.count - 1));
    class, _ := ge_tag_class(to_lower_copy(word));

    return class == .END_CODE;
}

// Whether `text` closes the block `\htmlonly` opened: `\endhtmlonly`, `\endlatexonly` and the like.
ge_is_end_format :: (text: string) -> bool {
    if text.count < 8 || (text[0] != #char "\\" && text[0] != #char "@") || !begins_with(slice(text, 1, text.count - 1), "end") return false;

    word, _ := ge_split_word(slice(text, 1, text.count - 1));

    return ends_with(word, "only");
}

// Writes a line inside `\code` ... `\endcode`: the line as it is, or the closing fence.
ge_cs_code_line :: (state: *Comment_State, text: string, body: string) {
    if ge_is_end_command(text) || begins_with(text, "```") {
        append(*state.output, "```\n");
        state.code = false;

        return;
    }

    spaces := 0;
    while spaces < state.code_indent && spaces < body.count && body[spaces] == #char " " spaces += 1;

    append(*state.output, slice(body, spaces, body.count - spaces));
    append(*state.output, "\n");
}

// Writes an empty line of the comment: it ends the paragraph and the state a tag set.
ge_cs_blank :: (state: *Comment_State) {
    ge_cs_flush(state);

    if state.fenced append(*state.output, "\n");
    else ge_comment_break(*state.output);

    state.skipping = false;
    state.in_list = false;
    state.in_table = false;
    state.pending = "";
}

// Starts the `\param` item of `rest`: `[out] name text`.
ge_cs_param :: (state: *Comment_State, rest: string) {
    remaining := rest;
    direction := "";

    if begins_with(remaining, "[") {
        close := find_index_from_left(remaining, #char "]");

        if close > 0 {
            words := to_lower_copy(slice(remaining, 1, close - 1));
            if contains(words, "out") direction = ifx contains(words, "in") then "(input and output) " else "(output) ";
            remaining = trim_left(slice(remaining, close + 1, remaining.count - close - 1));
        }
    }

    name, described := ge_split_word(remaining);
    if ends_with(name, ":") name = slice(name, 0, name.count - 1);

    // `\param x,y text` and `\param x, y text` document two names at once.
    while ends_with(name, ",") && described.count {
        next_name, after := ge_split_word(described);
        name = tprint("% %", name, next_name);
        described = after;
    }

    name = replace(name, ",", ", ");
    while contains(name, ",  ") name = replace(name, ",  ", ", ");

    ge_cs_start(state, tprint("- %: %%", name, direction, ge_inline_markup(described)), true);
}

// Writes the block a `\code` or `\verbatim` tag opens.
ge_cs_open_code :: (state: *Comment_State, line: Comment_Line, bodies: [] string, index: int) {
    ge_cs_flush(state);

    // `\code` is written one space in, and LLVM's examples three: the fence keeps only what is indented past the rest.
    state.code_indent = -1;

    for index + 1..bodies.count - 1 {
        text := trim(bodies[it]);
        if ge_is_end_command(text) || begins_with(text, "```") break;
        if !text.count continue;

        spaces := 0;
        while spaces < bodies[it].count && bodies[it][spaces] == #char " " spaces += 1;

        if state.code_indent < 0 || spaces < state.code_indent state.code_indent = spaces;
    }

    state.code_indent = max(state.code_indent, 0);
    ge_comment_break(*state.output);
    fallback := ifx line.label.count then line.label else "c";

    print_to_builder(*state.output, "```%\n", ifx line.tag == .VERBATIM then "text" else ge_code_language(line.rest, fallback));
    state.code = true;
}

// The sentence of a `\return` tag: `Returns` and its words, once when they begin with it.
ge_returns_text :: (rest: string) -> string {
    if begins_with_nocase(rest, "returns ") || begins_with_nocase(rest, "return ") return ge_inline_markup(rest);

    return tprint("Returns %", ge_lower_article(ge_inline_markup(rest)));
}

// `text` with its first word in lower case when it is an article, as `The given value` is after `Returns`.
ge_lower_article :: (text: string) -> string {
    if !(begins_with(text, "The ") || begins_with(text, "A ") || begins_with(text, "An ")) return text;

    return tprint("%1%2", slice("abcdefghijklmnopqrstuvwxyz", text[0] - #char "A", 1), slice(text, 1, text.count - 1));
}

// The text in the double quotes at the start of `text`, and what follows the closing quote; the whole text when it
// does not start with a quote.
ge_quoted :: (text: string) -> string, string {
    start := trim_left(text);
    if !start.count || start[0] != #char "\"" return "", start;

    close := find_index_from_left(start, #char "\"", 1);
    if close < 0 return slice(start, 1, start.count - 1), "";

    return slice(start, 1, close - 1), trim_left(slice(start, close + 1, start.count - close - 1));
}

// Starts the block a tag stands for: a list item, a `Returns` line, a labelled paragraph or an entry.
ge_cs_tag :: (state: *Comment_State, line: Comment_Line, bodies: [] string, index: int) {
    state.skipping = false;
    state.entries = "";

    rest := line.rest;
    tag := line.tag;

    if tag == .DROP_BLOCK {
        ge_cs_flush(state);
        state.skipping = true;
    } else if tag == .DROP_LINE || tag == .END_CODE {
        ge_cs_flush(state);
    } else if tag == .CODE || tag == .VERBATIM {
        ge_cs_open_code(state, line, bodies, index);
    } else if tag == .BRIEF || tag == .DETAILS {
        ge_cs_start(state, ge_inline_markup(rest));
    } else if tag == .PARAM {
        ge_cs_param(state, rest);
    } else if tag == .RETURNS {
        ge_cs_start(state, ifx rest.count then ge_returns_text(rest) else "");
        if !rest.count state.pending = "Returns ";
    } else if tag == .RETVAL {
        name, described := ge_split_word(rest);
        ge_cs_start(state, tprint("- Returns `%`: %", name, ge_inline_markup(described)), true);
    } else if tag == .THROWS {
        name, described := ge_split_word(rest);
        ge_cs_start(state, tprint("- Throws `%`: %", name, ge_inline_markup(described)), true);
    } else if tag == .FORMAT_ONLY {
        ge_cs_flush(state);
        state.format_only = true;
    } else if tag == .XREF {
        // `key "Heading" "List title" text`: the heading labels the paragraph.
        _, after_key := ge_split_word(rest);
        heading, after_heading := ge_quoted(after_key);
        _, text := ge_quoted(after_heading);

        ge_cs_start(state, ifx text.count then tprint("**%:** %", heading, ge_inline_markup(text)) else tprint("**%:**", heading));
    } else if tag == .IMAGE {
        // The file is not part of the output; its caption is the text.
        _, caption := ge_split_word(rest);
        _, caption = ge_split_word(caption);
        caption, _ = ge_quoted(caption);

        ge_cs_flush(state);
        if caption.count ge_cs_start(state, ge_inline_markup(caption));
    } else if tag == .SEE {
        if !rest.count return;

        if !state.see_count ge_cs_flush(state);
        ge_cs_see(state, rest);
    } else if tag == .COPYDOC {
        ge_cs_start(state, tprint("See %.", ge_reference(rest, rest)));
    } else if tag == .LABEL {
        ge_cs_start(state, ifx rest.count then tprint("**%:** %", line.label, ge_inline_markup(rest)) else tprint("**%:**", line.label));
    } else if tag == .PAR {
        ge_cs_start(state, ifx rest.count then tprint("**%**", ge_inline_markup(rest)) else "");
        ge_cs_flush(state);
        state.heading = true;
    } else if tag == .FIELD {
        ge_cs_start(state, tprint("- %: %", line.label, ge_inline_markup(rest)), true);
    } else if tag == .ITEM {
        ge_cs_start(state, tprint("- %", ge_inline_markup(rest)), true);
    } else if tag == .ENTRIES {
        ge_cs_flush(state);
        state.entries = ifx line.name == "output" then "(output) " else ifx line.name == "inout" then "(input and output) " else " ";
    }
}

// Starts a block for a line that is an entry of a list: `name :: text` under `@input:`, `Note : text`, or an indented
// `name : text` under a paragraph. Returns whether it was one.
ge_cs_entry :: (state: *Comment_State, text: string, body: string, blocks: bool) -> bool {
    // A line of `name :: text` under `@input:` or `@output:`.
    entry_name, entry_rest := ge_split_word(text);

    if state.entries.count && begins_with(entry_rest, "::") {
        direction := ifx state.entries == " " then "" else state.entries;
        ge_cs_start(state, tprint("- %: %%", entry_name, direction, ge_inline_markup(trim_left(slice(entry_rest, 2, entry_rest.count - 2)))), true);

        return true;
    }

    if !blocks return false;

    // `Note : text` is a labelled paragraph like `\note`.
    plain_label, plain_rest, is_label := ge_plain_label(text);

    if is_label {
        ge_cs_start(state, ifx plain_rest.count then tprint("**%:** %", plain_label, ge_inline_markup(plain_rest)) else tprint("**%:**", plain_label));

        return true;
    }

    // An indented `name : text` under a paragraph is an entry of a list.
    indent := 0;
    while indent < body.count && body[indent] == #char " " indent += 1;

    name_of_entry, entry_text, is_entry := ge_entry_line(text);

    if !is_entry || !entry_text.count || indent < 2 || state.fenced return false;

    if equal_nocase(name_of_entry, "return") || equal_nocase(name_of_entry, "returns") ge_cs_start(state, tprint("Returns %", ge_inline_markup(entry_text)));
    else ge_cs_start(state, tprint("- %: %", name_of_entry, ge_inline_markup(entry_text)), true);

    return true;
}

// Whether `text` starts with a tag the doc has no meaning for: `\foo`, or `@foo` that is no docmaker reference.
ge_is_unknown_tag :: (text: string) -> bool {
    if text.count < 2 || (text[0] != #char "@" && text[0] != #char "\\") || !is_alpha(text[1]) return false;

    // `@FT_Done_Face` at the start of a line is a reference, a word of the sentence.
    word, _ := ge_split_word(slice(text, 1, text.count - 1));

    // So is a command of the sentence: `\c name`, `\emoji smile`, `\f$ x \f$`, `\n`.
    for command: string.["c", "p", "a", "e", "em", "b", "ref", "emoji", "cite", "link", "n", "copydoc", "copybrief", "copydetails"] {
        if word == command return false;
    }

    if begins_with(word, "f$") || begins_with(word, "f[") || begins_with(word, "f(") return false;

    return !(contains(word, "_") || (word[0] >= #char "A" && word[0] <= #char "Z"));
}

// Adds the line `text` of prose to the paragraph in progress, after the block break its first words call for.
ge_cs_prose :: (state: *Comment_State, text: string, blocks: bool, nested: bool) {
    // The rows of a Markdown table and a heading are lines of their own: joining them to the text next to them breaks them.
    if blocks && ge_is_table_row(text) {
        ge_cs_flush(state);
        if !state.in_table ge_comment_break(*state.output);

        state.in_table = true;
        state.in_list = false;
        append(*state.output, ge_inline_markup(text));
        append(*state.output, "\n");

        return;
    }

    state.in_table = false;

    if blocks && ge_is_heading(text) {
        ge_cs_start(state, ge_inline_markup(text));
        ge_cs_flush(state);

        return;
    }

    line := ge_inline_markup(text);

    // A `*` bullet is a `-` one.
    if begins_with(text, "* ") line = tprint("- %", ge_inline_markup(slice(text, 2, text.count - 2)));

    item := begins_with(line, "- ") || ge_numbered_marker(line) > 0;
    quoted := begins_with(line, "> ");

    // An item of a list inside a list keeps its two spaces.
    if item && nested line = tprint("  %", line);

    // A tag the doc has no meaning for keeps its words, and is a block of its own like any tag.
    if blocks && ge_is_unknown_tag(text) {
        ge_cs_flush(state);
        ge_comment_break(*state.output);
    } else if item || quoted {
        ge_cs_flush(state);
        if !(item && state.in_list) && !quoted ge_comment_break(*state.output);
        state.in_list = item;
    }

    // A paragraph that starts with the word the tag stands for is not given it twice: `Returns Returns`.
    if state.pending.count && !begins_with_nocase(line, state.pending) line = tprint("%%", state.pending, ifx state.pending == "Returns " then ge_lower_article(line) else line);

    state.pending = "";

    if state.heading {
        ge_comment_break(*state.output);
        state.heading = false;
    }

    if builder_string_length(*state.paragraph) append(*state.paragraph, " ");

    append(*state.paragraph, line);
}

// Writes the line `bodies[index]`: text, a tag, a block of code or an empty line.
ge_cs_line :: (state: *Comment_State, bodies: [] string, index: int, blocks: bool) {
    body := bodies[index];
    text := trim(body);
    threshold := ifx state.fenced then state.fence_threshold else 4;
    code_indent := blocks && (ge_leading_spaces(body) >= threshold || begins_with(body, "\t"));

    if code_indent && ge_is_list_marker(text) code_indent = false;

    previous_blank := index == 0 || !trim(bodies[index - 1]).count;

    // Google writes an example under a line that ends in a colon, three spaces in, with no empty line before it.
    colon_start := false;
    run_indent := ge_leading_spaces(body);

    if blocks && !state.fenced && !state.code && !code_indent && !previous_blank && text.count && run_indent >= 3 && !ge_is_list_marker(text) && text[0] != #char "@" && text[0] != #char "\\" {
        above := trim(bodies[index - 1]);

        colon_start = ends_with(above, ":") && run_indent >= ge_leading_spaces(bodies[index - 1]) + 3 && ge_indented_run_language(bodies, index, run_indent).count > 0;
    }

    if colon_start {
        code_indent = true;
        previous_blank = true;
    }

    // A title indented by a tab after `//` is a line of text, not code, when a fence is drawn around it.
    low, high := ge_fence_bounds(text);
    if code_indent && !state.fenced && !state.code && (low > 0 || high < text.count) code_indent = false;

    // The decoration of a header's section titles carries no text, and would be joined to the line next to it.
    if !state.code && !state.fenced && !(code_indent && previous_blank) {
        plain := ge_strip_comment_fences(text);

        if !plain.count && text.count {
            ge_cs_flush(state);

            return;
        }

        text = plain;
    }

    if state.code {
        ge_cs_code_line(state, text, body);

        return;
    }

    // The lines of `\htmlonly` up to its end are for one output format.
    if state.format_only {
        if ge_is_end_format(text) state.format_only = false;

        return;
    }

    line := ge_parse_tag(text, blocks);

    if line.tag != .SEE ge_cs_end_see(state);

    // A block indented four spaces after an empty line is code to Markdown; it gets a fence that says what it is.
    indented := code_indent && !line.tagged && text.count > 0 && (previous_blank || state.fenced);
    language := ifx indented && !state.fenced then ge_indented_run_language(bodies, index, ifx colon_start then run_indent else 4) else "";

    // Sentences that are only indented are a paragraph.
    if indented && !state.fenced && !language.count indented = false;

    if state.fenced && !indented && !(!text.count && ge_indented_follows(bodies, index + 1)) {
        append(*state.output, "```\n");
        state.fenced = false;
    }

    if !text.count {
        ge_cs_blank(state);
    } else if indented {
        if !state.fenced {
            ge_cs_flush(state);
            if colon_start ge_comment_break(*state.output);

            print_to_builder(*state.output, "```%\n", language);
            state.fenced = true;
            state.fence_threshold = ifx colon_start then run_indent else 4;
            state.fence_strip = 0;

            if colon_start {
                state.fence_strip = run_indent;

                for index..bodies.count - 1 {
                    if !trim(bodies[it]).count || ge_leading_spaces(bodies[it]) < run_indent break;
                    state.fence_strip = min(state.fence_strip, ge_leading_spaces(bodies[it]));
                }
            }
        }

        append(*state.output, slice(body, min(state.fence_strip, ge_leading_spaces(body)), body.count - min(state.fence_strip, ge_leading_spaces(body))));
        append(*state.output, "\n");
    } else if begins_with(text, "```") {
        ge_cs_flush(state);
        ge_comment_break(*state.output);
        print_to_builder(*state.output, "%\n", ifx text == "```" then ge_fence_opening(bodies, index) else text);
        state.code = true;
    } else if line.tagged {
        ge_cs_tag(state, line, bodies, index);
    } else if !state.skipping && !ge_cs_entry(state, text, body, blocks) {
        ge_cs_prose(state, text, blocks, begins_with(body, "  ") && !begins_with(body, "    "));
    }
}

// `ge_comment_text`, with everything it allocates in temporary storage.
ge_comment_markdown :: (raw: string, width: int, blocks: bool) -> string {
    bodies := ge_comment_bodies(raw);

    state: Comment_State;
    state.width = width;

    for 0..bodies.count - 1 ge_cs_line(*state, bodies, it, blocks);

    if state.fenced append(*state.output, "```\n");

    ge_cs_end_see(*state);
    ge_cs_flush(*state);

    return ge_collapse_blank_lines(builder_to_string(*state.output));
}

// `text` with no empty line at its start or end and never more than one empty line in a row, fenced code included.
// A line of only spaces is empty.
//
// ```
// ge_collapse_blank_lines("\n\na\n\n\n\nb\n\n")   // "a\n\nb"
// ```
ge_collapse_blank_lines :: (text: string) -> string {
    result: String_Builder;
    previous_blank := true;
    pending := false;

    for raw: split(text, "\n") {
        line := trim_right(raw, " \t\r");

        if !line.count {
            // A blank line is written when the next line with text arrives, so none ends the text.
            if !previous_blank pending = true;
            previous_blank = true;
            continue;
        }

        if pending append(*result, "\n");
        if builder_string_length(*result) append(*result, "\n");

        append(*result, line);
        pending = false;
        previous_blank = false;
    }

    return builder_to_string(*result);
}
