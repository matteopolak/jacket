// A procedure that takes a list of names.
Name_Mapper :: #type ([] string);

// The command-line arguments of the program, as C strings. The runtime fills it in at start-up.
// Sources: [@mulej/jai_pico, src/modules/Runtime_Support.jai:260], [@lainlayer/xchatger, modules/XForms/module.jai:23]
__command_line_arguments: [] *u8;

// Set to stop the runtime from printing stack traces when the program fails.
__runtime_support_disable_stack_trace := false;

// The first member added to the context: the `Context_Base` every context starts with.
FIRST_ADD_CONTEXT :: #code #add_context #as using base: Context_Base;
