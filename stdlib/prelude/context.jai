// A procedure that takes a list of names.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:00:38], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:01:01], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:31]
Name_Mapper :: #type ([] string);

// The command-line arguments of the program, as C strings. The runtime fills it in at start-up.
// Sources: [@mulej/jai_pico, src/modules/Runtime_Support.jai:260], [@lainlayer/xchatger, modules/XForms/module.jai:23]
__command_line_arguments: [] *u8;

// Set to stop the runtime from printing stack traces when the program fails.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:44]
__runtime_support_disable_stack_trace := false;

// The first member added to the context: the `Context_Base` every context starts with.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:00:30], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:01:01], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:45]
FIRST_ADD_CONTEXT :: #code #add_context #as using base: Context_Base;
