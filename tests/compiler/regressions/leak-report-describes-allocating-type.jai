// A leak report at compile time asks for the program's types, and describing `Late` runs code that
// allocates: the report may not hold the memory debugger's lock then.
#import "Basic"()(MEMORY_DEBUGGER = true);

// Nothing else names this type, so the report is the first to describe it.
Late :: struct {
    text := #run -> string {
        return copy_string(tprint("% %", 1, 2.5));
    };
}

kept: *int;

#run {
    kept = New(int);
    lost := New(s64);
    lost = null;
    report := make_leak_report();

    defer deinit(*report);
    assert(report.sorted_summaries.count == 1);
}

main :: () {
    print("ok\n");
}

// Ours: jaic's leak report
//= stdout
//| ok
