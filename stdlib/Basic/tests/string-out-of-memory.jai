// The procedures that build a string report a failed allocation through `context.assertion_failed`. They have no error
// result, so an empty string alone would pass for an answer.
#import "Basic";
#import "String";
Text :: #import "Extensions/Text";

reports: int;

count_report :: (loc: Source_Code_Location, message: string) -> bool {
    reports += 1;
    return false;
}

refuse :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    return null;
}

report :: (name: string, result: string) {
    write_string(tprint("%: % bytes, % reports\n", name, result.count, reports));
    reports = 0;
}

main :: () {
    // Longer than the storage a builder starts with, so that it has to allocate.
    bytes: [6000] u8;

    for *bytes it.* = #char "a";

    long := string.{ bytes.count, bytes.data };
    result: string;

    context.assertion_failed = count_report;

    failing := Allocator.{ refuse, null };

    result = sprint("%", long,, failing);
    report("sprint", result);
    result = tprint("%", long,, failing);
    report("tprint", result);
    result = join(long, long,, failing);
    report("join", result);
    result = replace(long, "a", "b",, failing);
    report("replace", result);
    result = path_join(long, long,, failing);
    report("path_join", result);
    result = Text.replace(long, "a", "b",, failing);
    report("Text.replace", result);
}

// Ours: string building out of memory
//= stdout
//| sprint: 0 bytes, 1 reports
//| tprint: 0 bytes, 1 reports
//| join: 0 bytes, 1 reports
//| replace: 0 bytes, 1 reports
//| path_join: 0 bytes, 1 reports
//| Text.replace: 0 bytes, 1 reports
