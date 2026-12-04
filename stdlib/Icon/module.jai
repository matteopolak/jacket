// A build plugin that sets the icon of a Windows executable after the compiler writes it. Enable it with
// `+Icon -icon app.ico`.
//
// The icon must be an `.ico` file. Setting it needs a Windows compiler host and a Windows target; on any other
// combination the plugin logs that and leaves the executable unchanged.

#scope_file
#load "icon-plugin.jai";
