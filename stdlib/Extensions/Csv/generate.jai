#scope_module

FORMAT_NAME :: "Csv";

// What `@Csv(...)` takes on a field.
Csv_Note :: struct {
    name: string; @Example("user id")
    skip: bool;
} @Note("Csv")

Csv_Generation :: enum {
    DECODE;
    BIND;
    FREE_BORROWED;
    FREE;
    HEADER;
    ENCODE;
    CLEAN;
}

generate_csv :: (T: Type, mode: Csv_Generation) -> string {
    info := type_info(T);
    if info.type != .STRUCT {
        compiler_report("Csv requires a struct");
        return "";
    }

    out: String_Builder;
    if mode == .FREE || mode == .FREE_BORROWED append(*out, "defaults: type_of(value.*);\n");
    if mode == .DECODE append(*out, "columns := r.columns.data;\n");

    order := 0;

    for member: (cast(*Type_Info_Struct) info).members {
        if member.flags & .CONSTANT continue;

        reading, _ := read_format_note(member.notes, (cast(*Type_Info_Struct) info).name, member.name, Csv_Note);

        if reading.value.skip continue;

        name := member.name;

        if given(reading.given, "name") name = reading.value.name;

        leaf := member.type;
        if leaf.type == .POINTER leaf = (cast(*Type_Info_Pointer) leaf).pointer_to;

        if leaf.type != .INTEGER && leaf.type != .FLOAT && leaf.type != .BOOL && leaf.type != .STRING {
            compiler_report(tprint("Csv: unsupported field %", member.name));
            continue;
        }

        if leaf.type == .INTEGER && leaf.runtime_size > 8 compiler_report("Csv: integers wider than 64 bits are unsupported");
        if !name.count compiler_report("Csv: empty field name");
        if leaf.type == .FLOAT && leaf.runtime_size != 4 && leaf.runtime_size != 8 compiler_report("Csv: only float32 and float64 are supported");

        key := jai_quote(name);

        if mode == .DECODE {
            print(*out, "{\nindex := columns[%];\n", order);
            print(*out, "if index < 0 || index >= fields.count { fail(r, .HEADER, \"missing column\"); r.error.column_name = %; locate_error(r, -1); return false; }\n", key);
            print(*out, "if !read_cell(r, fields[index], *value.%, %) { locate_error(r, index); return false; }\n}\n", member.name, key);
        } else if mode == .BIND {
            print(*out, "array_add(*r.columns, member_column(*r.core, %, %));\n", key, order);
        } else if mode == .FREE_BORROWED {
            // Strings may be slices of the input, which the row does not own; a copy made for a cell
            // with doubled quotes (or an empty one at the end) is the row's, and so is a pointer. An empty cell
            // leaves a pointer null, which is not its default when the member has one.
            if member.type.type == .STRING {
                print(*out, "if value.%.data != defaults.%.data && !slice_of_input(reader, value.%) free_cell(*value.%);\n", member.name, member.name, member.name, member.name);
            } else if member.type.type == .POINTER {
                if leaf.type == .STRING print(*out, "if value.% && value.% != defaults.% && !slice_of_input(reader, value.%.*) free_cell(value.%);\n", member.name, member.name, member.name, member.name, member.name);

                print(*out, "if value.% != defaults.% free_pointer(*value.%);\n", member.name, member.name, member.name);
            }

            print(*out, "value.% = defaults.%;\n", member.name, member.name);
        } else if mode == .FREE {
            if member.type.type == .STRING {
                print(*out, "if value.%.data != defaults.%.data free_cell(*value.%);\n", member.name, member.name, member.name);
            } else if member.type.type == .POINTER {
                print(*out, "if value.% != defaults.% free_cell(*value.%);\n", member.name, member.name, member.name);
            }

            print(*out, "value.% = defaults.%;\n", member.name, member.name);
        } else if mode == .HEADER {
            print(*out, "array_add(*fields, %);\n", key);
        } else if mode == .CLEAN {
            if leaf.type != .STRING print(*out, "if fields[%].count free(fields[%].data);\n", order, order);
        } else {
            print(*out, "array_add(*fields, write_cell(value.%));\n", member.name);
        }

        order += 1;
    }

    if mode == .DECODE append(*out, "return true;\n");

    return builder_to_string(*out,, temp);
}
