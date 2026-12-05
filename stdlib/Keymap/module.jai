// Keyboard and mouse bindings that call procedures or pass command strings to a handler.
//
// A [Keymap_Set] holds named [Keymap]s. Register procedures with [add_proc], bind keys with [add_mapping] or
// [load_from_memory] and [load_from_file], and pass input events to [handle_event].

// test: skip_on(.WASM, reason = "needs the native SDL library, which has no wasm build")

#import "Basic";
#import "Input";
#import "Bucket_Array";
Gamepad :: #import "Gamepad";
File :: #import "File";
TH :: #import "Text_File_Handler";
#import "Text_File_Handler";
U :: #import "Unicode";

// Called when a bound key is pressed.
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:14:44], [@jblow-stream-2022-03-18-undo-situation, 3:32:10], [@jblow-stream-2020-07-23-programming-compiler-module-code-documenting, 0:31:47]
Key_Press_Proc :: #type ();

// Called with `true` when a bound key goes down and `false` when it is released.
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:14:44], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:50:02]
Key_Hold_Proc :: #type (down: bool);

#scope_module
// Why [add_mapping] refused a binding.
Add_Mapping_Error_Type :: enum {
    NO_ERROR;
    NONSENSICAL_MODIFIERS;
    UNKNOWN_COMMAND;
}
#scope_export

// One key with its modifiers, bound either to a registered procedure or to a command string.
// Sources: [@jblow-stream-2022-03-18-undo-situation, 3:24:58], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:27:12], [@jblow-stream-2020-07-23-programming-compiler-module-code-documenting, 0:31:37]
Single_Key_Mapping :: struct {
    utf32: u32;
    modifier_flags: Event.Modifier_Flags;
    // False flips the keymap's `ignore_modifier_keys` for this binding.
    respect_ignore_modifier_keys := true;
    // Index into the keymap's `procs`, or -1 when the binding is a command string.
    proc_index: s32 = -1;
    command_string: string;
    // Set while a held-key procedure is down.
    toggled_on: bool;
}

// A list of bindings and the procedures they can call.
// Sources: [@jblow-stream-2022-03-18-undo-situation, 3:20:10], [@dbechrd/jai-simpler, input.jai:15]
Keymap :: struct {
    // A registered procedure: `press_proc` runs on press, `toggle_proc` on press and release.
    Proc_Info :: struct {
        name: string;
        press_proc: Key_Press_Proc;
        toggle_proc: Key_Hold_Proc;
    }

    section_name: string;
    enabled := true;
    // When true, bindings match whatever modifiers are held.
    ignore_modifier_keys: bool;
    // Receives the command string of a binding that has no procedure.
    command_string_proc: (command: string);

    mappings: [..] Single_Key_Mapping;
    procs: [..] Proc_Info;
}

// The keymaps of a program. `default_keymap` receives binding lines that come before any `[section]`.
// Sources: [@dbechrd/jai-simpler, input.jai:10]
Keymap_Set :: struct {
    keymaps: Bucket_Array(Keymap, 8, true);
    default_keymap: *Keymap;
}

#load "keymap-actions.jai";
#load "keymap-text.jai";
