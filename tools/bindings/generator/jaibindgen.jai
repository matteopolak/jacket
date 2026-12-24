// The bindings generator as a program: writes one module's declarations from a request file, with
// Bindings_Generator. Compiled once, it needs no stdlib when it runs.
//
//     jaibindgen REQUEST.json
//     jaibindgen --help
//
// The request holds a `Module` (engine.jai) as data, so a library is described without compiling any Jai, with
// the system the declarations are for and the folders of its headers. `jacket` writes it from a recipe
// (docs/tools/recipes.md).
#import "Basic";
#import "File";
#import "Extensions/Json";

WINDOWS :: #import,file "for_target.jai"(TARGET = .WINDOWS);
LINUX :: #import,file "for_target.jai"(TARGET = .LINUX);
MACOS :: #import,file "for_target.jai"(TARGET = .MACOS);
IOS :: #import,file "for_target.jai"(TARGET = .IOS);
ANDROID :: #import,file "for_target.jai"(TARGET = .ANDROID);
WASM :: #import,file "for_target.jai"(TARGET = .WASM);

// The part of a request that chooses the instance that reads the rest.
Chosen :: struct @json(default) {
    os: string;
}

HELP :: #string END
usage: jaibindgen REQUEST.json

Writes a module's declarations from a request file, which `jacket dep add` and `jacket dep sync` write.
It reads headers with this machine's libclang, of LLVM 21 or newer (Apple clang 21 or newer):
  LLVM_PREFIX       an LLVM install to take it from, instead of the place below
  macOS             the developer folder `xcode-select -p` prints
  Linux             the install the `clang` on PATH belongs to
  Windows           Program Files\LLVM
END

main :: () {
    args := get_command_line_arguments();

    if args.count == 2 && (args[1] == "--help" || args[1] == "-h") {
        print("%", HELP);
        return;
    }

    if args.count != 2 {
        print("%", HELP);
        exit(2);
    }

    text, found := read_entire_file(args[1]);
    if !found {
        print("cannot read %\n", args[1]);
        exit(1);
    }

    chosen, error := from_json(Chosen, text);
    if error.kind != .NONE {
        print("%:%:%: % (%)\n", args[1], error.line, error.column, error.message, error.path);
        exit(2);
    }

    if chosen.os == {
        case "windows"; WINDOWS.run(args[1], text);
        case "linux"; LINUX.run(args[1], text);
        case "macos"; MACOS.run(args[1], text);
        case "ios"; IOS.run(args[1], text);
        case "android"; ANDROID.run(args[1], text);
        case "wasm"; WASM.run(args[1], text);
        case;
            print("%: no system `%`\n", args[1], chosen.os);
            exit(2);
    }
}
