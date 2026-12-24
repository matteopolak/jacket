// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Io.open_file on a path longer than the 260 characters Windows allows without the `\\?\` prefix.

// Ours: Io files
#import "Basic";
#import "String";
Fs :: #import "Extensions/File";
#load "support/suite.jai";

opens_long_paths :: () {
    folder, made := Fs.make_temp_dir("jai-io-long-path-");

    assert(!Fs.failed(made), "%", Fs.describe(made));
    defer Fs.remove_temp_dir(*folder);

    segment: [90] u8;

    for *segment it.* = #char "d";

    name := cast(string) segment;
    deep := tprint("%/%/%/%", folder.path, name, name, name);

    assert(deep.count > 260);

    created := Fs.make_dir(deep, parents = true);

    assert(!Fs.failed(created), "%", Fs.describe(created));

    path := tprint("%/out.txt", deep);
    file, error := Io.open_file(path, .WRITE);

    assert(error == .NONE, "writing: %", error);
    Io.write(*file, "hello");
    Io.close(*file);

    file, error = Io.open_file(path);

    assert(error == .NONE, "reading: %", error);

    buffer: [16] u8;
    count := Io.read(*file, buffer);

    assert(cast(string) array_view(buffer, 0, count) == "hello", "% bytes", count);
    Io.close(*file);
}

main :: () {
    run_group(opens_long_paths);
    print("ok\n");
}

//= exit 0
//= stdout
//| ok
