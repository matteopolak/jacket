// Turns the assert dialog of [interactive_assert] on or off. Off, failures are only printed.
// Sources: [@code-213, src/host.jai:35], [@code-214, examples/example_common.jai:15]
set_report_mode :: (interactive: bool) {
    State.interactive_reporting = interactive;
}

#scope_file
State :: #import "internal/debug-state";
