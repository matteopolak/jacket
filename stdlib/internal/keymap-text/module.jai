#import "Basic";
#import "Input";
Names :: #import "internal/input/key-names";

// Why a binding was refused.
Refusal :: enum {
    NO_ERROR;
    NONSENSICAL_MODIFIERS;
    UNKNOWN_COMMAND;
}

// Writes the binding lines of `keymap` in the text format `load_from_file` reads, without a `[section]` header.
write_mappings :: (builder: *String_Builder, keymap: *$K) {
    for mapping: keymap.mappings {
        assert(!mapping.modifier_flags.cmd_meta_pressed, "keymap persistence grammar has no Meta modifier prefix");
        if mapping.modifier_flags.shift_pressed append(builder, "S-");
        if mapping.modifier_flags.ctrl_pressed append(builder, "C-");
        if mapping.modifier_flags.alt_pressed append(builder, "A-");
        if !mapping.respect_ignore_modifier_keys append(builder, "N-");

        name, owned := Names.name_for_key(cast(Key_Code) mapping.utf32);

        append(builder, name);
        if owned free(name);

        append(builder, " ");

        if mapping.proc_index < 0 {
            append(builder, ":");
            append(builder, mapping.command_string);
        } else append(builder, keymap.procs[mapping.proc_index].name);

        append(builder, "\n");
    }
}
