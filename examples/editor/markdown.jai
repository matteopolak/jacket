// The Markdown a language server answers with, drawn as widgets: fenced code in the editor's colours and mono font, rules,
// lists and wrapped paragraphs. Inline marks (code spans, emphasis, backslash escapes) are dropped from the text, which keeps
// the words; a paragraph that is one emphasised phrase is drawn muted.

Markdown_Kind :: enum u8 {
    PARAGRAPH;
    CODE;
    RULE;
    ITEM;
}

Markdown_Block :: struct {
    kind: Markdown_Kind;
    language: string; // of a fenced block
    text: string; // a paragraph or item with its inline marks removed; the lines of a code block
    muted: bool; // the paragraph is one emphasised phrase
}

// The blocks of `source`. The strings live in temporary storage.
//
// ```jai
// blocks := markdown_blocks("```jai\nf :: ()\n```\n\n---\n\nSees `x`.");
// assert(blocks.count == 3 && blocks[0].kind == .CODE && blocks[0].text == "f :: ()" && blocks[1].kind == .RULE && blocks[2].text == "Sees x.");
// ```
markdown_blocks :: (source: string) -> [] Markdown_Block {
    blocks: [..] Markdown_Block;
    blocks.allocator = temp;

    paragraph := "";
    in_item := false;
    i := 0;

    flush :: (blocks: *[..] Markdown_Block, paragraph: *string, in_item: *bool) {
        if paragraph.count {
            block := Markdown_Block.{ kind = ifx in_item.* then .ITEM else .PARAGRAPH };
            raw := paragraph.*;

            block.muted = !in_item.* && raw.count > 2 && raw[0] == #char "*" && raw[1] != #char "*" && raw[raw.count - 1] == #char "*";
            block.text = markdown_plain(raw);
            array_add(blocks, block);
        }

        paragraph.* = "";
        in_item.* = false;
    }

    while i < source.count {
        end := i;
        while end < source.count && source[end] != #char "\n" end += 1;

        line := Str.slice(source, i, end - i);

        i = end + 1;

        trimmed := Str.trim(line);
        ticks := fence_length(trimmed);

        if ticks > 0 {
            flush(*blocks, *paragraph, *in_item);

            code := "";
            first := true;

            while i < source.count {
                end = i;
                while end < source.count && source[end] != #char "\n" end += 1;

                inner := Str.slice(source, i, end - i);

                i = end + 1;

                closing := Str.trim(inner);

                if fence_length(closing) >= ticks && closing.count == fence_length(closing) break;

                code = ifx first then inner else tprint("%\n%", code, inner);
                first = false;
            }

            array_add(*blocks, .{ kind = .CODE, language = Str.trim(Str.slice(trimmed, ticks, trimmed.count - ticks)), text = code });
        } else if !trimmed.count {
            flush(*blocks, *paragraph, *in_item);
        } else if is_rule(trimmed) {
            flush(*blocks, *paragraph, *in_item);
            array_add(*blocks, .{ kind = .RULE });
        } else if trimmed.count > 2 && (Str.begins_with(trimmed, "- ") || Str.begins_with(trimmed, "* ")) {
            flush(*blocks, *paragraph, *in_item);
            paragraph = Str.trim(Str.slice(trimmed, 2, trimmed.count - 2));
            in_item = true;
        } else {
            paragraph = ifx paragraph.count then tprint("% %", paragraph, trimmed) else trimmed;
        }
    }

    flush(*blocks, *paragraph, *in_item);

    return blocks;
}

// The number of backticks `line` starts with when there are at least three; otherwise 0.
fence_length :: (line: string) -> int {
    count := 0;

    while count < line.count && line[count] == #char "`" count += 1;

    return ifx count >= 3 then count else 0;
}

// Three or more of one of `-`, `*` and `_`, and nothing else.
is_rule :: (line: string) -> bool {
    if line.count < 3 return false;

    mark := line[0];

    if mark != #char "-" && mark != #char "*" && mark != #char "_" return false;

    for line if it != mark return false;

    return true;
}

// `text` without code span fences, emphasis marks and the backslashes of escapes.
//
// ```jai
// assert(markdown_plain("`a b` is \\*not\\* **bold**") == "a b is *not* bold");
// ```
markdown_plain :: (text: string) -> string {
    builder: Str.String_Builder;
    builder.allocator = temp;

    i := 0;

    while i < text.count {
        c := text[i];

        if c == #char "\\" && i + 1 < text.count {
            Str.append(*builder, Str.slice(text, i + 1, 1));
            i += 2;
        } else if c == #char "`" {
            run := 0;
            while i + run < text.count && text[i + run] == #char "`" run += 1;

            // The span ends at the next run of the same length; a run with no end is text.
            start := i + run;
            end := start;
            found := false;

            while end < text.count {
                length := 0;
                while end + length < text.count && text[end + length] == #char "`" length += 1;

                if length == run {
                    found = true;
                    break;
                }

                end += max(length, 1);
            }

            if found {
                code := Str.slice(text, start, end - start);

                if code.count > 2 && code[0] == #char " " && code[code.count - 1] == #char " " code = Str.slice(code, 1, code.count - 2);

                Str.append(*builder, code);
                i = end + run;
            } else {
                Str.append(*builder, Str.slice(text, i, run));
                i += run;
            }
        } else if c == #char "*" {
            i += 1;
        } else {
            Str.append(*builder, Str.slice(text, i, 1));
            i += 1;
        }
    }

    return Str.builder_to_string(*builder,, temp);
}

// Draw `source` into the open container, wrapping text at `width` points.
markdown :: (source: string, width: float) {
    t := theme();

    for block: markdown_blocks(source) {
        if block.kind == {
            case .PARAGRAPH;
                // An emphasised phrase on its own line titles the part below it.
                options := Text_Options.{ wrap_width = width, muted = block.muted };

                if block.muted {
                    options.weight = .SEMIBOLD;
                    options.size = caption_size();
                }

                label(block.text, options);
            case .ITEM;
                for row(.{ gap = 6, align = .START }) {
                    label("•", .{ accent = true });
                    label(block.text, .{ wrap_width = width - 14 });
                }
            case .RULE;
                for column(.{ height = 1, background = t.outline }) {}
            case .CODE;
                code_block(block.text, block.language);
        }
    }
}

// Lines of code, coloured by the editor's highlighter when they are Jai (or have no stated language).
code_block :: (code: string, language: string) {
    t := theme();
    size := t.mono_size;
    jai := !language.count || language == "jai";

    for column(.{ gap = 0, padding = 6, background = t.editor_surface, radius = 4 }) {
        start := 0;

        while start <= code.count {
            end := start;
            while end < code.count && code[end] != #char "\n" end += 1;

            code_line(Str.slice(code, start, end - start), jai, size);
            start = end + 1;
        }
    }
}

// One line as a run of labels, one for each stretch a single span colours.
code_line :: (line: string, jai: bool, size: float) {
    spans: [..] Highlight_Span;
    spans.allocator = temp;

    if jai highlight_jai(line, 0, null, *spans);

    // The span that colours each byte: the first one listed, as in the editor; -1 for none.
    owner := NewArray(line.count, s32,, temp);

    for *owner it.* = -1;

    for span, index: spans {
        for at: max(span.start, 0)..min(span.end, line.count) - 1 {
            if owner[at] < 0 owner[at] = cast(s32) index;
        }
    }

    for row(.{ gap = 0 }) {
        if !line.count label(" ", .{ font = .MONO, size = size });

        start := 0;

        while start < line.count {
            end := start + 1;
            while end < line.count && owner[end] == owner[start] end += 1;

            color: Color;
            if owner[start] >= 0 color = spans[owner[start]].color;

            label(Str.slice(line, start, end - start), .{ font = .MONO, size = size, color = color, no_elide = true });
            start = end;
        }
    }
}
