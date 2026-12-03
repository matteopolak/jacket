// Maps keys, mouse buttons and gamepad buttons to procedures or command strings, and reads the
// bindings from text files.
//
// Make a `Keymap_Set`, add keymaps with `add_keymap`, register the procedures the file may name with
// `add_proc`, load a bindings file with `load_from_file` or `load_from_memory`, and pass every input
// event to `handle_event`. `save_to_file` writes the bindings back; comments and the original
// order are not kept.
//
// ```jai,no_run
// #import "Input";
//
// set: Keymap_Set;
// game := add_keymap(*set, "game");
// set.default_keymap = game;
// add_proc(game, "jump", () {
//     /* ... */
// });
// assert(load_from_memory(*set, "[1]\nSpace jump\n"));
//
// while true {
//     update_window_events();
//     for events_this_frame handle_event(*set, it);
// }
// ```

// Called when a bound key is pressed.
Key_Press_Proc :: #type ();
// Called with true when a bound key goes down and with false when it comes up.
Key_Hold_Proc :: #type (bool);

// A named group of bindings and the procedures they can call.
Keymap :: struct {
    procs: [..] Proc_Info;
    mappings: [..] Single_Key_Mapping;

    // Receives the text of every `:command` binding when it fires.
    command_string_proc: (command: string);

    // When true, bindings fire whatever modifier keys are held, unless they ask otherwise.
    ignore_modifier_keys := false;

    Proc_Info :: struct {
        name: string;
        press_proc: Key_Press_Proc;
        toggle_proc: Key_Hold_Proc;
    }

    section_name: string;
    enabled := true;
}

// One binding: a key, the modifiers it needs, and what it runs.
Single_Key_Mapping :: struct {
    utf32: u32;
    respect_ignore_modifier_keys := true;
    // True while a hold procedure has been told the key is down.
    toggled_on := false;
    modifier_flags: Modifier_Flags;

    // The command text of a `:command` binding.
    command_string: string;
    // The index in `Keymap.procs` of a named procedure, or -1 for a command.
    proc_index: s32 = -1;
}

// Keymaps that are tried in order; the first to handle an event wins.
Keymap_Set :: struct {
    keymaps: Bucket_Array(Keymap, 16, true);
    // Where bindings go before the first `[section]` line.
    default_keymap: *Keymap;
}

Add_Mapping_Error_Type :: enum u8 {
    NO_INFORMATION_ABOUT_THE_ERROR :: 0;
    NONSENSICAL_MODIFIERS :: 1;
    UNKNOWN_COMMAND :: 2;
    NO_ERROR :: 3;
}

#load "../internal/input/keymap-actions.jai";
#load "../internal/input/keymap-text.jai";

#scope_module
#import "Basic";
#import "Input";
#import "Bucket_Array";
TH :: #import "Text_File_Handler";
Gamepad :: #import "Gamepad";
U :: #import "Unicode";
File :: #import "File";

Text_File_Handler :: TH.Text_File_Handler;
Modifier_Flags :: Event.Modifier_Flags;
