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
    // Tracks every allocation, so leaks can be reported.
    MEMORY_DEBUGGER := false,
    // Compiles `assert` out when `false`.
    ENABLE_ASSERT := true,
    // The memory debugger's implementation, to replace it with your own.
    REPLACEMENT_INTERFACE: $I/interface Memory_Debugger_Interface = Memory_Debugger_Interface,
    // Lets the memory debugger draw its live view.
    VISUALIZE_MEMORY_DEBUGGER := true,
    // Overwrites temporary storage when it is reset, to expose stale pointers.
    TEMP_ALLOCATOR_OVERWRITE_MEMORY := false,
    // Fills temporary storage with a recognizable byte when it is freed. It does what `TEMP_ALLOCATOR_OVERWRITE_MEMORY` does.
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
// debugger is on: they are about a quarter of Basic's source.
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
