// The compile-time readers: they read a note where it is written and report what is wrong as a
// compile error. Call them in `#run` or in a metaprogram.

// The note `N` on a member of `owner`, and whether it is there.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// Label :: struct {
//     text: string; @Positional @Required
// }
// Form :: struct {
//     name: string; @Label("Your name")
// }
//
// first_label :: () -> string {
//     form := cast(*Type_Info_Struct) type_info(Form);
//     label, found := Reflect.member_note(form, form.members[0], Label);
//     return label.text;
// }
//
// LABEL :: #run first_label();
//
// assert(LABEL == "Your name");
// ```
member_note :: (owner: *Type_Info_Struct, member: Type_Info_Struct_Member, $N: Type) -> N, bool {
    reading := read_note(member.notes, N);
    where := tprint("%.%", owner.name, member.name);

    report_notes(member.notes, type_info(N), where, reading.problems, struct_location(owner));

    if reading.found check_target(type_info(N), member.type, where, struct_location(owner));

    return reading.value, reading.found;
}

// The note `N` on the struct described by `info`, and whether it is there.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// Table :: struct {
//     name: string; @Positional @Required
// }
// User :: struct {
//     id: int;
// } @Table("users")
//
// table_name :: () -> string {
//     table, found := Reflect.struct_note(cast(*Type_Info_Struct) type_info(User), Table);
//     return table.name;
// }
//
// NAME :: #run table_name();
//
// assert(NAME == "users");
// ```
struct_note :: (info: *Type_Info_Struct, $N: Type) -> N, bool {
    reading := read_note(info.notes, N);

    report_notes(info.notes, type_info(N), info.name, reading.problems, struct_location(info));

    if reading.found check_target(type_info(N), info, info.name, struct_location(info));

    return reading.value, reading.found;
}

// The note `N` on a declaration a metaprogram reads. An error points at the note's own line.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
// Compiler :: #import "Compiler";
//
// Bench :: struct {
//     iterations: u32 = 1; @Positional
// }
//
// // In a metaprogram's message loop, for each Compiler.Code_Declaration:
// check_declaration :: (declaration: *Compiler.Code_Declaration) {
//     bench, found := Reflect.declaration_note(declaration, Bench);
// }
// ```
declaration_note :: (declaration: *Compiler.Code_Declaration, $N: Type) -> N, bool {
    texts: [..] string;
    texts.allocator = temp;

    for declaration.notes array_add(*texts, it.text);

    reading := read_note(texts, N);
    location: Source_Code_Location;
    name := note_name(type_info(N));

    for declaration.notes if same_name(note_head(it.text), name) {
        location = Compiler.make_location(it);

        break;
    }

    if !location.fully_pathed_filename location = Compiler.make_location(declaration);

    report_notes(texts, type_info(N), declaration.name, reading.problems, location);

    if reading.found {
        check_target(type_info(N), declaration.type, declaration.name, location);
    }

    return reading.value, reading.found;
}

// A member and what its note `N` says.
Member_Note :: struct(Note_Type: Type) {
    name: string;
    found: bool;
    value: Note_Type;
}

// The note `N` of every member of `S`, in member order, to keep as a constant so that nothing is
// parsed while the program runs.
//
// ```jai
// Reflect :: #import "Extensions/Reflect";
//
// Width :: struct {
//     columns: u8; @Positional @Required
// }
// Row :: struct {
//     id: int; @Width(8)
//     name: string;
// }
//
// WIDTHS :: #run Reflect.member_notes(Row, Width);
//
// assert(WIDTHS[0].found && WIDTHS[0].value.columns == 8 && !WIDTHS[1].found);
// ```
member_notes :: ($S: Type, $N: Type) -> [(cast(*Type_Info_Struct) type_info(S)).members.count] Member_Note(N) {
    notes: [(cast(*Type_Info_Struct) type_info(S)).members.count] Member_Note(N);
    info := cast(*Type_Info_Struct) type_info(S);

    for member: info.members {
        value, found := member_note(info, member, N);
        notes[it_index] = .{ name = member.name, found = found, value = value };
    }

    return notes;
}

#scope_module

// The name notes of the note struct `info` go by.
note_name :: (info: *Type_Info) -> string {
    problems: [..] Problem;
    problems.allocator = temp;

    return struct_rules(cast(*Type_Info_Struct) info, *problems).note.name;
}

#scope_file

Compiler :: #import "Compiler";

struct_location :: (info: *Type_Info_Struct) -> Source_Code_Location {
    return Compiler.compiler_get_struct_location(get_current_workspace(), info);
}

// Reports the problems of a note as one error, and warns about a note that seems to be this one
// misspelled.
report_notes :: (notes: [] string, info: *Type_Info, where: string, problems: [] Problem, location: Source_Code_Location) {
    name := note_name(info);

    for notes {
        head := note_head(it);

        if same_name(head, name) continue;

        if name.count >= 4 && head.count && lowered(head[0]) == lowered(name[0]) && edit_distance(head, name) == 1 {
            Compiler.compiler_report(tprint("`@%` on % is not read; did you mean `@%`?", head, where, name), location, mode = .WARNING);
        }
    }

    if !problems.count return;

    builder: String_Builder;

    for problems {
        if it_index append(*builder, "\n");

        print_to_builder(*builder, "`@%` on %: %", name, where, it.message);
    }

    Compiler.compiler_report(builder_to_string(*builder,, temp), location);
}

// Reports a note struct with `@On` that is written on something else.
check_target :: (note: *Type_Info, on: *Type_Info, where: string, location: Source_Code_Location) {
    problems: [..] Problem;
    problems.allocator = temp;
    rules := struct_rules(cast(*Type_Info_Struct) note, *problems);

    if !rules.on return;

    target := Note_Targets.OTHER;

    if on if on.type == {
        case .BOOL; target = .BOOL;
        case .INTEGER; target = .INTEGER;
        case .FLOAT; target = .FLOAT;
        case .STRING; target = .STRING;
        case .ENUM; target = .ENUM;
        case .STRUCT; target = .STRUCT;
        case .ARRAY; target = .ARRAY;
        case .POINTER; target = .POINTER;
        case .PROCEDURE; target = .PROCEDURE;
        case;
    }

    if !(rules.on & target) {
        Compiler.compiler_report(tprint("`@%` on %: this note is for % only", rules.note.name, where, rules.on), location);
    }
}
