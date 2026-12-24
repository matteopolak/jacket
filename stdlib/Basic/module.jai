// The everyday toolbox: printing, strings and string builders, dynamic arrays, allocation and temporary storage,
// `assert`, logging, time, and a few reflection helpers.
//
// - Print with `print`, build text with `tprint` (temporary storage) or `sprint` (allocated), and write by hand with a
//   `String_Builder`.
// - Grow arrays with `array_add`; allocate with `New`, `NewArray` and `alloc`; scratch memory comes from `temp`.
// - Time is an `Apollo_Time`; `current_time_monotonic` is the clock for timing.
//
// ```jai
// numbers: [..] int;
// defer array_free(numbers);
// for 1..3 array_add(*numbers, it * it);
// assert(tprint("%", numbers) == "[1, 4, 9]");
// ```

#module_parameters()(
    // Tracks every allocation, so leaks can be reported. It also runs during compile-time execution, where it never connects to a viewer.
    // Zero-byte ranges are not recorded. `Pool` and `Flat_Pool` are tracked like any other allocator: their reset and
    // `fini` end every range they handed out, and a pool shows in leak reports as its blocks.
    // Sources: [@franciscozacarias/imgui-jai-presentation, Source/Main.jai:2], [@luisthiamnye/butterytaskbar2, main.jai:6], [@giopat/kiwix-syncher, main.jai:151]
    MEMORY_DEBUGGER := false,
    // Compiles `assert` out when `false`.
    // Sources: [@petengine/petengine, source/engine/first.jai:504], [@luisthiamnye/butterytaskbar2, main.jai:6], [@valignatev/hitboxer, main.jai:1730]
    ENABLE_ASSERT := true,
    // The memory debugger's implementation, to replace it with your own.
    // Sources: [@franciscozacarias/imgui-jai-presentation, Source/Main.jai:2], [@seg4lt/jai-c-compiler, src/main.jai:67]
    REPLACEMENT_INTERFACE: $I/interface Memory_Debugger_Interface = Memory_Debugger_Interface,
    // Lets the memory debugger draw its live view. It tries to connect to a separate viewer on Linux, macOS and Windows every half second; no viewer running is not an error, and tracking works either way.
    // Sources: [@franciscozacarias/imgui-jai-presentation, Source/Main.jai:2], [@giopat/kiwix-syncher, main.jai:151], [@alecgoncharow/tinyrenderer-jai, src/main.jai:24]
    VISUALIZE_MEMORY_DEBUGGER := true,
    // Overwrites temporary storage when it is reset, to expose stale pointers.
    // Sources: [@irvingwash/metal, source/main.jai:101], [@petengine/petengine, source/engine/first.jai:504], [@valignatev/hitboxer, main.jai:1728]
    TEMP_ALLOCATOR_OVERWRITE_MEMORY := false,
    // Fills temporary storage with a recognizable byte (`0xda`) when it is freed. It has the same effect as `TEMP_ALLOCATOR_OVERWRITE_MEMORY`: either one turns the fill on.
    // Sources: [@luisthiamnye/butterytaskbar2, main.jai:6], [@irvingwash/mechjet, modules/GLTF/test.jai:9]
    TEMP_ALLOCATOR_POISON_FREED_MEMORY := false
) {
    #scope_file
    Memory_Debugger_Interface :: Interface_Definition.Memory_Debugger_Interface;
    Interface_Definition :: #import "internal/basic-interface";
    #scope_export
}

#load "preamble.jai";
#load "allocation.jai";
#load "memory-debugger.jai";
#load "leak-types.jai";
#load "leak-reports.jai";
#load "leak-traces.jai";
#load "visualization-api.jai";

// The report builder and the memory viewer are only parsed when the memory
// debugger is on.
#if MEMORY_DEBUGGER {
    #load "leak-builder.jai";
    #load "visualization-events.jai";
    #load "visualization.jai";
    #load "visualization-packets.jai";
}

#load "arrays.jai";
#load "scalar.jai";
#load "builder.jai";
#load "format-types.jai";
#load "format-integer.jai";
#load "format-support.jai";
#load "numeric-conversion.jai";
#load "decimal-to-binary.jai";
#load "binary-to-decimal.jai";
#load "powers-of-five.jai";
#load "format-float.jai";
#load "format-type-names.jai";
#load "format-aggregate.jai";
#load "format-enum.jai";
#load "format.jai";
#load "logging.jai";
#load "stream-helpers.jai";
#load "stack-traces.jai";
#load "reflection.jai";
#load "parsing.jai";
#load "integer128.jai";
#load "apollo.jai";
#load "time-errors.jai";
#load "clock-calendar.jai";
#load "calendar-text.jai";
#load "filetime.jai";
#load "windows-clock.jai";
#load "windows-calendar.jai";
#load "elapsed-time.jai";
#load "temporary.jai";
#if OS == .LINUX || OS == .ANDROID || OS == .MACOS || OS == .IOS #load "filesystem.jai";
#if OS == .WINDOWS #load "filesystem-windows.jai";
#if OS == .WASM #load "process-wasm.jai";
#if OS == .WASM #load "filesystem-wasm.jai";
#load "arguments.jai";
#load "array-scan.jai";

Min :: min;
Max :: max;

#scope_module
// The interface of Basic's own memory debugger: `REPLACEMENT_INTERFACE` is this unless a program brings its own.
Own_Debugger_Interface :: Memory_Debugger_Interface;
