// Turns the assert dialog of [interactive_assert] on or off. It starts on. Off, failures are only printed.
// Sources: [@kevinw/peel, src/host.jai:35], [@kevinw/sgpu, examples/example_common.jai:15]
set_report_mode :: (interactive: bool) {
    Reporting.interactive_reporting = interactive;
}

#scope_file
Reporting :: #import,file "../internal/debug-state/reporting.jai";
