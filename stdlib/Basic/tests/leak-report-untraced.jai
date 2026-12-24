// test: only(.MACOS,.LINUX,.WINDOWS)
// Ours: a report whose leaks have no stack trace, as a release build's have none, says why they are not told apart.
B :: #import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);
S :: #import "String";

capture :: (message: string, data: *void, info: Log_Info) {
    B.append(cast(*B.String_Builder) data, message);
}

report_text :: (report: D.Leak_Report) -> string {
    builder: B.String_Builder;

    {
        new_context := context;
        new_context.logger = capture;
        new_context.logger_data = *builder;

        push_context new_context {
            D.log_leak_report(report);
        }
    }

    return B.builder_to_string(*builder);
}

main :: () {
    options := D.Leak_Report_Options.{ scan_global_memory_to_remove_leaks = false };
    traced := D.alloc(16);

    memset(traced, 0, 16);
    report := D.make_leak_report(options);

    // A release build records no traces, so there the line is expected.
    B.assert(S.contains(report_text(report), "No leak has a stack trace") == !context.stack_trace);
    D.deinit(*report);
    D.free(traced);

    // What every summary of a release build looks like.
    summary := D.Leak_Summary.{ count = 1, bytes = 24 };
    summaries: [1] *D.Leak_Summary = .[*summary];
    untraced: D.Leak_Report;
    untraced.sorted_summaries = summaries;
    B.assert(S.contains(report_text(untraced), "No leak has a stack trace"));
    B.print("ok\n");
}

//= stdout
//| ok
