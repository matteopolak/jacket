// test: only(.LINUX) timeout(60)
// `read_entire_file` reads a file whose reported length is zero, as the ones under `/proc` are, to its end.
// Ours: found by review of the module.
#import "Basic";
#import "File";
#import "String";

main :: () {
    status, ok := read_entire_file("/proc/self/status");

    assert(ok && begins_with(status, "Name:"), "% %", ok, status);
    free(status);

    line, found := read_entire_file("/proc/self/cmdline", zero_terminated = true);

    assert(found && line.count > 1 && line.data[line.count] == 0);
    free(line);

    // Longer than one read.
    maps, mapped := read_entire_file("/proc/self/smaps");

    assert(mapped && maps.count > 4096, "%", maps.count);
    free(maps);
    print("ok\n");
}

//= stdout
//| ok
