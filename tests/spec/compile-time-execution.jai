// Checks the rules of docs/spec/compile-time/compile-time-execution.md.
#import "Basic";
#import "Compiler";
#import "File";
#import "Process";
#import "String";

// ctexec.1 / ctexec.2: the forms of #run and what their results become.
factorial :: (n: int) -> int {
    if n <= 1 return 1;
    return n * factorial(n - 1);
}

F10 :: #run factorial(10); // expression form, a constant

NAMES :: #run -> [3] string {
    return .["a", "b", "c"];
}; // body with a return type

CHOSEN :: #run -> Type {
    return u16;
}; // a Type

initialized_global := #run factorial(5); // a global initializer
#assert F10 == 3628800;
#assert CHOSEN == u16;

// ctexec.3: top-level #run directives run in declaration order; top-level #asserts are
// evaluated after all of them, so this one, written before the last #run, sees three steps.
#no_reset run_order: [3] int;
#no_reset run_steps := 0;

#run {
    run_order[run_steps] = 1;
    run_steps += 1;
}

#assert run_steps == 3;

#run {
    run_order[run_steps] = 2;
    run_steps += 1;
}

#run {
    run_order[run_steps] = 3;
    run_steps += 1;
}

// ctexec.5: #compile_time is true while compile-time code runs and false at run time.
PHASE :: #run -> bool {
    return #compile_time;
};

#assert PHASE;

// ctexec.11: compile-time code reads files and starts processes.
own_source_mentions_marker :: () -> bool {
    text, ok := read_entire_file(#file);
    if !ok return false;
    return contains(text, "ctexec-11-marker");
}

SOURCE_READ :: #run own_source_mentions_marker();

echo_output :: () -> string {
    // `echo` is a command of the Windows shell, not a program.
    #if OS == .WINDOWS {
        // cmd.exe echoes quotes verbatim, so pass the words separately: an argument with a space is quoted.
        result, output := run_command("cmd", "/c", "echo", "from", "child", capture_and_return_output = true);
    } else {
        result, output := run_command("echo", "from child", capture_and_return_output = true);
    }

    if result.exit_code != 0 return "";

    return trim(output);
}

// The browser engine cannot start processes.
#if OS != .WASM CHILD_OUTPUT :: #run echo_output();

// ctexec.12: foreign procedures are callable at compile time. The browser engine has no C
// library to call into.
#if OS != .WASM {
    libc :: #system_library "libc";
    c_abs :: (x: s32) -> s32 #foreign libc "abs";
    FOREIGN_ABS :: #run c_abs(-12);
    #assert FOREIGN_ABS == 12;
}

// ctexec.13: `#run,stallable` is accepted and runs like a plain #run, synchronously.
#no_reset stall_steps := 0;

#run,stallable {
    stall_steps += 1;
}

#assert stall_steps == 1;
STALLED :: #run,stallable factorial(4);

// ctexec.4: a top-level #run that needs a #placeholder waits until a metaprogram defines it.
PROGRAM :: #string JAI
#import "Basic";
#placeholder Width;
Doubled :: #run Width * 2;
#run {
    assert(Width == 9, "top-level #run saw the placeholder's value");
}
main :: () { #assert Doubled == 18; }
JAI

#run {
    w := compiler_create_workspace("placeholder run");
    opts := get_build_options(w);
    opts.output_type = .NO_OUTPUT;
    set_build_options(opts, w);
    compiler_begin_intercept(w);
    add_build_string(PROGRAM, w);
    added := false;
    failed := false;

    while true {
        msg := compiler_wait_for_message();
        if msg.kind == .PHASE && !added {
            phase := cast(*Message_Phase) msg;
            if phase.phase == .TYPECHECKED_ALL_WE_CAN {
                add_build_string("Width :: 9;", w);
                added = true;
            }
        }

        if msg.kind == .COMPLETE {
            failed = (cast(*Message_Complete) msg).error_code != .NONE;
            break;
        }
    }

    compiler_end_intercept(w);
    assert(added, "ctexec.4: the metaprogram defined the placeholder");
    assert(!failed, "ctexec.4: the waiting #run succeeded once the placeholder existed");
}

// ctdata.1: scalars, strings and types computed by #run become constants.
seven :: () -> int {
    return 3 + 4;
}

greeting :: () -> string {
    return sprint("hello %", 5);
}

pick_type :: () -> Type {
    return float64;
}

SEVEN :: #run seven();
GREETING :: #run greeting();
PICKED :: #run pick_type();
#assert SEVEN == 7;
#assert PICKED == float64;

// ctdata.2: a pointer into a global stays a pointer to that global.
anchor: [4] int;

point_at_anchor :: () -> *int {
    return *anchor[2];
}

ANCHOR_PTR :: #run point_at_anchor();

// ctdata.3: heap memory reached from the result is copied along, recursively.
Link :: struct {
    value: int;
    next: *Link;
}

build_chain :: () -> *Link {
    first := New(Link);
    first.value = 10;
    first.next = New(Link);
    first.next.value = 20;
    first.next.next = New(Link);
    first.next.next.value = 30;

    return first;
}

CHAIN :: #run build_chain();

// ctdata.4: small integers cast to pointers keep their numeric value.
small_pointer :: () -> *u8 {
    return cast(*u8) 0x40;
}

SMALL_PTR :: #run small_pointer();

// ctdata.14: a sign-extended handle (top bit set) cast to a pointer keeps its value too.
Opaque_Handle :: *struct {
    unused: u8;
};

TOP_BIT_HANDLE :: cast(Opaque_Handle) (cast(s64) (cast,trunc(s32) 0x80000000));

// ctdata.6: union members are copied as raw bytes.
Either :: union {
    as_pointer: *int;
    as_number: s64;
}

Holder :: struct {
    tag: int;
    payload: Either;
}

make_holder :: () -> Holder {
    h: Holder;
    h.tag = 2;
    h.payload.as_number = 0x1234_5678;
    return h;
}

HOLDER :: #run make_holder();

// ctdata.7: the doc's example (a struct holding a string and an array built with array_add).
Item :: struct {
    name: string;
    tags: [] int;
}

make_item :: () -> Item {
    arr: [..] int;
    for 1..4 array_add(*arr, it * it);
    return .{ "sq", arr };
}

TABLE :: #run make_item();

// ctdata.8 / ctdata.9 / ctdata.11: compile-time writes to globals are undone before main,
// except for #no_reset globals and initializers that are themselves #run results.
counter := 5;
#no_reset keep := 0;

#run {
    counter = 99;
    keep = 7;
}

calls := 0;

counted :: () -> int {
    calls += 1;
    return 64;
}

initialized := #run counted();

Marker_Type :: struct {
    a: u32;
    b: u16;
}

marker_global: Marker_Type;

// Execution model: the same procedure gives the same result at compile time and at run time.
fibonacci :: (n: int) -> int {
    a, b := 0, 1;

    for 1..n {
        a, b = b, a + b;
    }

    return a;
}

FIB_AT_COMPILE_TIME :: #run fibonacci(20);

// A value computed at compile time can select code: conditions resolved at compile time leave no runtime branch.
HAS_FEATURE :: #run fibonacci(5) == 5;

#if HAS_FEATURE {
    feature_name :: () -> string {
        return "on";
    }
} else {
    feature_name :: () -> string {
        return "off";
    }
}

// A struct has the same size in compile-time memory and in the program.
Sized :: struct {
    a: u8;
    b: s64;
    c: u16;
}

SIZE_AT_COMPILE_TIME :: #run size_of(Sized);

// A procedure may take its arguments from compile-time results, including arrays, and return a type.
total :: (values: [] int) -> int {
    sum := 0;
    for values sum += it;
    return sum;
}

TOTAL :: #run total(.[1, 2, 3, 4]);

type_for_width :: (bits: int) -> Type {
    if bits == 8 return u8;
    return s64;
}

NARROW :: #run type_for_width(8);

Shade :: enum {
    DARK;
    LIGHT;
}

pick_shade :: () -> Shade {
    return .LIGHT;
}

SHADE :: #run pick_shade();

// A procedure may require that an argument is fixed at compile time.
bits_in :: ($N: int) -> int {
    storage: [N] u8;
    return storage.count;
}

BITS :: #run bits_in(6);

HALF :: #run -> float64 {
    return 0.5;
};

main :: () {
    // ctexec.1 / ctexec.2
    assert(F10 == 3628800, "ctexec.2: expression form");
    assert(NAMES[0] == "a" && NAMES[2] == "c", "ctexec.2: body with return type");
    assert(CHOSEN == u16, "ctexec.1: #run yields a Type");
    assert(initialized_global == 120, "ctexec.1: #run as a global initializer");
    local := #run factorial(6);

    assert(local == 720, "ctexec.2: #run inside a procedure body");

    // ctexec.3
    assert(run_order[0] == 1 && run_order[1] == 2 && run_order[2] == 3, "ctexec.3: declaration order");

    // ctexec.5
    assert(PHASE, "ctexec.5: #compile_time inside #run");
    assert(!#compile_time, "ctexec.5: #compile_time in main");

    // ctexec.11
    assert(SOURCE_READ, "ctexec.11: read_entire_file at compile time");
    #if OS != .WASM assert(CHILD_OUTPUT == "from child", "ctexec.11: run_command output at compile time");

    // ctexec.13
    assert(stall_steps == 1, "ctexec.13: #run,stallable ran once");
    assert(STALLED == 24, "ctexec.13: #run,stallable result");

    // ctdata.1
    assert(SEVEN == 7, "ctdata.1: int constant");
    assert(GREETING == "hello 5", "ctdata.1: string constant");
    assert(PICKED == float64, "ctdata.1: Type constant");

    // ctdata.2
    assert(ANCHOR_PTR == *anchor[2], "ctdata.2: pointer into a global");
    anchor[2] = 55;
    assert(ANCHOR_PTR.* == 55, "ctdata.2: the pointer aliases the live global");

    // ctdata.3
    assert(CHAIN.value == 10, "ctdata.3: first node");
    assert(CHAIN.next.value == 20, "ctdata.3: second node");
    assert(CHAIN.next.next.value == 30, "ctdata.3: third node");
    assert(CHAIN.next.next.next == null, "ctdata.3: chain ends");

    // ctdata.4
    assert(cast(u64) SMALL_PTR == 0x40, "ctdata.4: small pointer value kept");

    // ctdata.14
    assert(cast(u64) TOP_BIT_HANDLE == 0xFFFF_FFFF_8000_0000, "ctdata.14: sign-extended handle kept");

    // ctdata.6
    assert(HOLDER.tag == 2, "ctdata.6: plain field");
    assert(HOLDER.payload.as_number == 0x1234_5678, "ctdata.6: union bytes kept as written");

    // ctdata.7
    assert(TABLE.name == "sq", "ctdata.7: name");
    assert(TABLE.tags.count == 4, "ctdata.7: tags count");
    assert(TABLE.tags[0] == 1 && TABLE.tags[1] == 4 && TABLE.tags[2] == 9 && TABLE.tags[3] == 16,
           "ctdata.7: tags");
    assert(tprint("% %", TABLE.name, TABLE.tags) == "sq [1, 4, 9, 16]", "ctdata.7: printed form");

    // ctdata.8 / ctdata.11
    assert(counter == 5, "ctdata.8: compile-time write to a global is undone");
    assert(keep == 7, "ctdata.11: #no_reset global keeps the compile-time write");
    assert(tprint("counter = %, keep = %", counter, keep) == "counter = 5, keep = 7", "ctdata.11");

    // ctdata.9
    assert(initialized == 64, "ctdata.9: #run initializer keeps its value");
    assert(calls == 0, "ctdata.9: the side effect of the #run is undone");

    // ctdata.12: every type the program uses has a descriptor in the type table.
    info := get_runtime_info();

    assert(info.type_table.count > 0, "ctdata.12: the type table is filled");
    found := false;
    for info.type_table if it == type_info(Marker_Type) found = true;

    assert(found, "ctdata.12: user struct is in the type table");
    found_int := false;
    for info.type_table if it == type_info(int) found_int = true;

    assert(found_int, "ctdata.12: int is in the type table");

    // ctdata.13: globals live inside one of the reported data segments.
    assert(info.global_data_info != null, "ctdata.13: global data info exists");
    segments := info.global_data_info.segment_info;

    assert(segments.count > 0, "ctdata.13: there are data segments");
    address := cast(u64) *marker_global;
    inside := false;

    for segments {
        start := cast(u64) it.data.data;
        if address >= start && address < start + cast(u64) it.data.count inside = true;
    }

    assert(inside, "ctdata.13: a global lies inside a reported segment");

    // Execution model: results equal the run-time results of the same code.
    assert(FIB_AT_COMPILE_TIME == fibonacci(20) && feature_name() == "on");
    assert(SIZE_AT_COMPILE_TIME == size_of(Sized));
    assert(TOTAL == 10 && type_of(NARROW) == Type && NARROW == u8);
    assert(SHADE == .LIGHT && HALF == 0.5);

    // A compile-time argument is fixed by the call; the same procedure also runs at run time.
    assert(BITS == 6 && bits_in(3) == 3);
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Process import and compile-time child process"]
// test.interpreter_only: true
