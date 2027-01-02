// jaifmt as a WASI command, built to jaifmt.wasm with `jaic -os wasm`:
//
//     jaic jaifmt/wasm.jai -os wasm -O2 -no_debug_info -exe jaifmt.wasm
//     node --no-warnings tools/wasi_run.ts jaifmt.wasm --config-text $'[format]\nindent-width = 2' < in.jai
//     node tools/browser/check_jaifmt_wasm.ts wasi jaifmt.wasm target/jaifmt   # compare with the native build
//
// The build needs `wasm-ld`. The module needs Memory64, so pages without it run playground.jai
// in the wasm interpreter instead.
//
// It formats the Jai source read from stdin, on one thread, and writes the result to stdout,
// exiting 0. Options are parsed by Extensions/Args (see `HELP`): a bad command line exits 2.
// On a config or format error it prints `jaifmt: ...` to stderr, prints nothing to stdout
// and exits 1, like the playground driver (playground.jai).

main :: () {
    options, set := Args.parse(Options, HELP);

    config: Format_Config;

    if set.config_text {
        parsed, failure_ok := parse_config(options.config_text);
        ok := failure_ok.kind == .NONE;
        error := error_text(failure_ok);

        if !ok fail("%: %", JACKET_CONFIG_FILE_NAME, error);

        config = parsed;
    }

    source, read_ok := read_standard_input();
    if !read_ok fail("%: cannot read standard input", options.name);

    formatted, failure_ok := format_source(source, config);
    ok := failure_ok.kind == .NONE;
    error := error_text(failure_ok);

    if !ok fail("%:%", options.name, error);

    write_string(formatted);
}

#scope_file

#import "Basic";
#import "Extensions/Jai_Format";
Args :: #import "Extensions/Args";

Options :: struct {
    config_text: string; @Arg(value="TEXT", env="JAIFMT_CONFIG_TEXT")
    name: string = "main.jai"; @Arg(value="FILE")
}

HELP :: Args.Help(Options).{
    about = "Formats the Jai source on standard input and writes it to standard output.",
    config_text = "The jacket.toml text, not a path (default: the built-in defaults)",
    name = "The input's name in messages",
};

libc :: #system_library "libc";
c_read :: (fd: s32, buffer: *void, count: u64) -> s64 #foreign libc "read";

read_standard_input :: () -> string, bool {
    builder: String_Builder;
    chunk: [16384] u8;

    while true {
        got := c_read(0, chunk.data, chunk.count);
        if got < 0 return "", false;
        if got == 0 break;
        append(*builder, chunk.data, got);
    }

    return builder_to_string(*builder), true;
}

// Prints `jaifmt: ` and the message to stderr and exits 1.
fail :: (format: string, args: ..Any) {
    print("jaifmt: %\n", tprint(format, ..args), to_standard_error = true);
    exit(1);
}
