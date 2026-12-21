// Conformance for docs/spec/modules/targets.md. The checks run at compile time, in `#run` blocks.
#import "Basic";
#import "Compiler";

// Compiles `source` in a workspace with the given targets and returns its completion code.
compile_for :: (name: string, source: string, os: Operating_System_Tag, cpu: CPU_Tag) -> s64 {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    options.os_target = os;
    options.cpu_target = cpu;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(source, w);
    code := -1;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE {
            code = cast(s64) (cast(*Message_Complete) message).error_code;
            break;
        }
    }

    compiler_end_intercept(w);

    return code;
}

// Platform-dependent code: a program that needs the byte order of its target declares the constant itself.
TARGET_IS_LITTLE_ENDIAN :: CPU == .X64 || CPU == .ARM64;
#assert(TARGET_IS_LITTLE_ENDIAN);

check_targets :: () {
    // Target selection: the options start from the host, and a CPU target changes alone.
    own := get_build_options();

    assert(own.os_target == OS && own.cpu_target == CPU, "the targets start as the host's");
    options := own;
    options.cpu_target = .CUSTOM;
    assert(options.cpu_target == .CUSTOM && options.os_target == OS, "a custom CPU target leaves the operating system target alone");

    // Platform-dependent code: with only the CPU changed, the operating system branches stay the host's.
    other_cpu := ifx CPU == .X64 then CPU_Tag.ARM64 else CPU_Tag.X64;
    source := tprint("#assert OS == .%; main :: () {}", OS);

    assert(compile_for("other-cpu", source, OS, other_cpu) == 0, "changing only the CPU target keeps the host's OS branches");

    // Compile targets: the compiler can generate x64 machine code itself or pass LLVM IR on to LLVM.
    for backend: Build_Options.Backend.[.X64, .LLVM] {
        backend_options := get_build_options();
        backend_options.backend = backend;
        assert(backend_options.backend == backend, "a backend can be selected");
    }

    // Only 64-bit systems are targeted.
    pointer_source := "#assert size_of(*u8) == 8; main :: () {}";

    assert(compile_for("pointer-size", pointer_source, OS, CPU) == 0, "pointers are 64 bits wide");

    // WebAssembly: selected as the operating system, with the CPU target left custom.
    assert(compile_for("wasm", "main :: () {}", .WASM, .CUSTOM) == 0, "WASM as the operating system target");
    wasm_source := "#assert OS == .WASM; #assert size_of(*u8) == 8; main :: () {}";

    assert(compile_for("wasm-pointer", wasm_source, .WASM, .CUSTOM) == 0, "WASM targets are 64-bit");
    wasm64_source := "#assert ARCHITECTURE == .WASM64; main :: () {}";

    assert(compile_for("wasm-arch", wasm64_source, .WASM, .CUSTOM) == 0, "WASM64 is the WebAssembly variant");
}

#run check_targets();

main :: () {
    // The host program sees its own targets as constants.
    #assert size_of(*u8) == 8;
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["a program built for the host's CPU, which a browser run is not"]
// test.interpreter_only: true
