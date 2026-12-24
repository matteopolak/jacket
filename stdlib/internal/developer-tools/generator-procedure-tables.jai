// The structs of `procedure_tables`: the functions of the headers as members, and a flag for each section.
#scope_module

// What the headers say about the functions of the tables.
Procedure_Tables :: struct {
    sections: [..] Header_Section;
    files: [..] CXFile; // The headers whose sections are read.
    functions: Table(string, int); // The section that the text of a header has a function in.
    macros: Table(string, bool); // The macros that are defined.
    generator: *Generator;
}

// `#ifndef NAME` and `#define NAME 1` to the `#endif`, as lines of `file`.
Header_Section :: struct {
    name: string;
    file: CXFile;
    first: int;
    last: int;
}

// Reads the sections of the headers that the functions and constants of the output are from.
pt_read :: (tables: *Procedure_Tables, generator: *Generator) {
    tables.generator = generator;

    for generator.global_scope.members if it && it.kind == .MACRO_DEFINITION table_set(*tables.macros, it.name, true);

    for generator.flattened_global_scope_members {
        file := it.location.file;
        if (it.kind != .FUNCTION && it.kind != .MACRO_DEFINITION) || !file || array_find(tables.files, file) continue;
        if should_be_omitted(it, it.parent) continue;

        array_add(*tables.files, file);
        path := clang_getFileName(file);

        defer clang_disposeString(path);
        text, found := PT_File.read_entire_file(to_string(clang_getCString(path)));
        if found pt_read_header(tables, file, text);
    }
}

// Whether the tables have `declaration`: a function of the headers or the flag of a section.
pt_holds :: (tables: *Procedure_Tables, declaration: *Declaration) -> bool {
    if declaration.kind == .FUNCTION return true;

    return declaration.kind == .MACRO_DEFINITION && pt_flag(tables, declaration) != null;
}

// Appends the struct `table`. False, with an error, when a function has no form as a member.
pt_write :: (tables: *Procedure_Tables, builder: *String_Builder, table: Procedure_Table, sections: [] Binding_Section) -> bool {
    print_to_builder(builder, "\n#scope_export\n// The functions of the library: those that are looked up are pointers, which are null until they are set.\n");
    print_to_builder(builder, "% :: struct #type_info_procedures_are_void_pointers #type_info_no_size_complaint {\n", table.name);

    // Two headers can have a section of the same name.
    flags: Table(string, bool);

    defer deinit(*flags);

    for tables.sections {
        if !pt_takes(table, it.name) || !table_contains(*tables.macros, it.name) || table_contains(*flags, it.name) continue;

        table_set(*flags, it.name, true);
        print_to_builder(builder, "    %: bool;\n", it.name);
    }

    for sections {
        if it.declaration.kind != .FUNCTION continue;

        section := pt_section(tables, it.declaration);
        if section && !pt_takes(table, section.name) continue;

        if !pt_write_member(builder, it, section != null || pt_has_pointer_type(tables, it.declaration)) {
            log_error("Bindings_Generator: the function % cannot be a member of %\n", it.declaration.name, table.name);
            builder.failed = true;
            return false;
        }
    }

    append(builder, "}\n");

    return true;
}

#scope_file

pt_read_header :: (tables: *Procedure_Tables, file: CXFile, text: string) {
    // The section each open `#if` starts, or -1.
    open: [..] int;

    defer array_free(open);
    lines := split(text, "\n");

    defer array_free(lines);
    guard := pt_guard(lines);

    for lines {
        directive, rest := pt_directive(it);

        if !directive && open.count {
            section := -1;
            for started: open if started >= 0 section = started;

            name := pt_function(it);
            if name && section >= 0 && !table_contains(*tables.functions, name) table_set(*tables.functions, name, section);
        }

        if directive == {
            case "if"; #through;
            case "ifdef"; array_add(*open, -1);

            case "ifndef";
                array_add(*open, -1);
                if it_index == guard || it_index + 1 >= lines.count continue;

                following, defined := pt_directive(lines[it_index + 1]);
                name, value := pt_word(defined);

                if following != "define" || name != pt_word(rest) || trim(value) != "1" continue;

                open[open.count - 1] = tables.sections.count;
                array_add(*tables.sections, .{ name = name, file = file, first = it_index + 1, last = lines.count });

            case "endif";
                if !open.count continue;

                started := pop(*open);
                if started >= 0 tables.sections[started].last = it_index + 1;
        }
    }
}

// The name of the function that `line` starts to declare, or "".
pt_function :: (line: string) -> string {
    text := trim(line);
    if !text || !is_alpha(text[0]) || begins_with(text, "typedef") return "";

    end := find_index_from_left(text, #char "(");
    if end < 0 return "";

    head := trim_right(slice(text, 0, end));
    start := head.count;

    while start > 0 && is_alnum(head[start - 1]) start -= 1;

    return slice(head, start, head.count - start);
}

// The line that opens the guard around the header, which is no section of it, or -1.
pt_guard :: (lines: [] string) -> int {
    first := -1;
    depth: int;
    closed: bool;

    for lines {
        directive := pt_directive(it);
        if !directive continue;

        // Something follows what the first directive opened.
        if closed return -1;

        if first < 0 first = it_index;

        if begins_with(directive, "if") depth += 1;
        else if directive == "endif" depth -= 1;

        if !depth closed = true;
    }

    return first;
}

// The preprocessor directive on `line` and what follows it, or "".
pt_directive :: (line: string) -> string, string {
    text := trim_left(line);
    if !text || text[0] != #char "#" return "", "";

    directive, rest := pt_word(slice(text, 1, text.count - 1));

    return directive, rest;
}

// The first word of `text` and what follows it.
pt_word :: (text: string) -> string, string {
    start := trim(text);

    end := 0;
    while end < start.count && !array_find(PT_SPACES, start[end]) end += 1;

    return slice(start, 0, end), slice(start, end, start.count - end);
}

PT_SPACES :: u8.[#char " ", #char "\t", #char "\r"];

// The innermost section that has `declaration`, or null. It can be one that the compiler skips, when an earlier header
// declares its functions and defines its flag.
pt_section :: (tables: *Procedure_Tables, declaration: *Declaration) -> *Header_Section {
    line := cast(s64) declaration.location.line;

    inner: *Header_Section;

    for *tables.sections if it.first <= line && line <= it.last && it.file == declaration.location.file inner = it;
    if inner return inner;

    found, named := table_find(*tables.functions, declaration.name);
    if found return *tables.sections[named];

    return null;
}

// The section whose flag is the macro `declaration`, or null.
pt_flag :: (tables: *Procedure_Tables, declaration: *Declaration) -> *Header_Section {
    for *tables.sections if it.name == declaration.name return it;
    return null;
}

// Whether the headers have a type for a pointer to the function: `PFNGLACTIVETEXTUREPROC` for `glActiveTexture`.
pt_has_pointer_type :: (tables: *Procedure_Tables, declaration: *Declaration) -> bool {
    for tables.generator.global_scope.members {
        if !it || it.kind != .TYPEDEF || it.name.count != declaration.name.count + 7 continue;
        if !begins_with(it.name, "PFN") || !ends_with(it.name, "PROC") continue;
        if equal_nocase(slice(it.name, 3, declaration.name.count), declaration.name) return true;
    }

    return false;
}

pt_takes :: (table: Procedure_Table, section: string) -> bool {
    // Without a name that it takes, a table takes every section but those it leaves out.
    taken := true;
    for table.sections if !begins_with(it, "!") taken = false;

    for table.sections {
        if begins_with(it, "!") {
            if pt_matches(section, slice(it, 1, it.count - 1)) return false;
        } else if pt_matches(section, it) taken = true;
    }

    return taken;
}

// Whether `name` is `pattern`, in which a `*` stands for any text.
pt_matches :: (name: string, pattern: string) -> bool {
    star := find_index_from_left(pattern, #char "*");
    if star < 0 return name == pattern;

    rest := slice(pattern, star + 1, pattern.count - star - 1);
    return name.count >= star + rest.count && begins_with(name, slice(pattern, 0, star)) && ends_with(name, rest);
}

// Writes the function that `section` declares, with its comment, as a member: a pointer when it is `looked_up`.
pt_write_member :: (builder: *String_Builder, section: Binding_Section, looked_up: bool) -> bool {
    head := tprint("% :: ", gm_name(section.declaration));
    lines := split(section.text, "\n");

    defer array_free(lines);
    written := false;

    for lines {
        if !it continue;

        if !begins_with(it, head) || !looked_up {
            print_to_builder(builder, "    %\n", it);
            if begins_with(it, head) written = true;
            continue;
        }

        foreign := find_index_from_right(it, " #foreign ");
        if foreign < 0 return false;

        print_to_builder(builder, "    %: %;\n", gm_name(section.declaration), slice(it, head.count, foreign - head.count));
        written = true;
    }

    return written;
}

PT_File :: #import "File";
#import "Basic";
#import "Hash_Table";
#import "String";
