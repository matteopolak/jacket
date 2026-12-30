// @ts-check
// What the coder of playground links (playground-link.mjs) knows before it reads a program. Both parts
// belong to the `j1` link format, so a change to a single character here breaks every link made so
// far. Something better needs a new format beside `j1`.

// Lines of this repository's Jai, picked for how much of other programs they predict. Two blank
// lines end a program.
export const SAMPLE = String.raw`    check(x > 0);

    print("%\n", x);
    node.enclosing_load = *file;
        print("ERROR: not all configured Io workers completed\n");
    else return null;
}
    assert(held == 1, "Shift was let go by another key's release");
    padded := sprint("%", formatInt(1, minimum_digits = 100));
}

which :: (info: *Type_Info_Struct) -> int {
main :: () {
    #assert !#exists(N.interactive_assert);


    numbers := int.[1, 2, 3, 4, 5];
    table: Table(string, int);
    parts := split("a,b,c", #char ",");

    assert(parts.count == 3 && parts[2] == "c");
#import "Basic";
R :: #import "Runtime_Support";
set :: (p: *int) { p.* += 9; }
    print("named pasteboard provider explicitly unavailable\n");
}

/* Counts the pieces of a pair
}

draw :: (font: *S.Dynamic_Font, x: s64, y: s64, color: Vector4, effects: S.Font_Effects = 0) {
        visited += 1;
        seen[it_index] -= 1;
    p: Point = ---;
    return size_of(type_of(p));
    empty := make_script_project();
        sleep_milliseconds(10);
    }
    }

    assert(items.count == 2);
    if trace.count != 1 || trace[0].count != size_of(*void) * 2 + 2 D.abort(.Failure);
    #if OS != .WASM Io.io_run(() {
    assert(cast,no_check(u64) read == 0xffff_ffff_ffff_ffff);
Data :: struct {
    x: int;
    add_build_file(tprint("%profiler-declared-type-modify-input.jai", #filepath), w);
    if status != 0 exit(2);
    return input;
}
    repeated_flags, repeated_name := get_capabilities(context.default_allocator);
    actual := ifx mode == .ALLOCATE && size == 0 then 1 else size;
    for 1..3 print("fiber %: %\n", it, checksums[it]);
    before := SDL.SDL_GameControllerEventState(-1);

    G.init_gamepad();
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    plugin := C.get_plugin();
        }

        print("packed % files into %\n", files.count, pack_path);
    assert(wide.low == 0 && wide.high == -1);
#import "Extensions/System";

#load "store.jai";
    report := D.make_leak_report(.{ scan_global_memory_to_remove_leaks = false });
    D.set_report_mode(false);
    T.table_reset(*D.ignored_asserts);
    assert(!D.is_debugger_present());
    immediate_quad(10, 10, 100, 100, .{ 1, 1, 0, 1 });
    swap_buffers(window);
    for summary: report.sorted_summaries {
        count += summary.child_count;
    invalid: [6][] string = .[
        .["-unknown"], .["-csv"], .["-min_size"],
    producer_thread: Thread;
    mutex: Mutex;
    guard: u64;
}
    compiler_end_intercept(w);

    return built;
Token :: enum u32 {
    FIRST :: 7;
}

operator *[] :: (using holder: Holder, index: int) -> *holder.Elem {
    for start: 0..7 for count : 1..26 for place : 0..count - 1 {
Directive :: struct #type_info_procedures_are_void_pointers {
    a := 1;
    result: [..] int;

    for values {
    pool: Pool;

    defer release(*pool);
        for Input.get_window_resizes() {
    content, ok := read_entire_file(path, log_errors = false);
    R.__element_duplicate(bytes.data + 4, 5, 3);
    for i: 0..3 assert(bytes[i] == 0xa5);
        leap.day_of_month_starting_at_0 = 28;
exchange :: (left: *$T, right: *T) {
    second := seconds_since_init();
    a: int = 3;
    b := 4;
#import "Sort";

Entry :: struct {
    failure := check();
    if failure print("compile-time failure: %\n", failure);
        label := tprint("input of % bytes", data.count);
    print("FAIL (line %): %\n", loc.line_number, what);
    for row: 0..2 {
G :: #import "GetRect";
Simp :: #import "Simp";
   and returns them as one number. */
        result, output := P.run_command("/bin/sh", "-c", "printf done", capture_and_return_output = true, timeout_ms = 10000);
    minimum := to_s128(cast(s64) (-9223372036854775807 - 1));
WIDTH :: 320;
HEIGHT :: 240;
}

#program_export "jai_start"
    saved := true;
    buffer: [64] u8;
        value := R.random_get_within_range(*state, 10, 2);

        assert(value >= 2 && value <= 10);
    init_string_builder(*recursive);
    assert(n == 7, "an assignment takes a call on the right");
    frames = "Close the window after this many frames (default: unlimited)",
times_two :: (x: int) -> int {
    return x * 2;
}
    assert(F.write_entire_file(args[1],args[2]));
}
    check(result.status == 200, "and a stream can be opened again once they have ended");
printf :: (format: *u8, args: ..Any) -> s32 #foreign libc;
    outer := table_find_pointer(*value.nested, "outer");
}

Vec2 :: #bake_arguments Vector(N = 2);
    if kind == {
        case #char "+"; return 1;
main :: () {
    assert(public_alpha == 17, "except preserves names when its filter is absent");


    sum = x + 1;
    difference = x - 1;
    set_working_directory(root);
            name := it.expression.header.name;
                break;
            }
        }
    SDL_Init(SDL_INIT_VIDEO);
    i := 0;
    while i < 10 {
    assert(memory != null);
    memset(memory, 42, 8);
DAY_SECONDS :: 86400;

wait :: (elapsed: int, angle: float) -> int, float {
    n := 5;
    zero := n - n;
nested :: (early: bool) {
    I.Automatic_Zone(0);
    while true {
        index := -1;
#import "Extensions/Testing";

Point :: struct {
    event: SDL_Event;
alias :: registered;
readonly :: #run C.add_global_data(u8.[5, 7], .READ_ONLY);
W :: #import "Windows";

#assert size_of(W.M128A) == 16;
    sound_player_shutdown();
    destroy(*ready);
    left[0] = 0;
    assert(removed_rows == 3 && grid.count == 0);
    array_free(grid);
counter: int;

bump :: () -> int {
    previous := context.assertion_failed;
            print("FAIL: % does not format a second time: %\n", path, error_text(failure_twice));
        target := base + offset;
Handler :: #type (signal: s32) #c_call;
    name: string;
    children: [..] Tree;
#if OS == .MACOS || OS == .LINUX {
    assert(E.module_value == 8, "module scope names are reached through the module name");
        kind := slice(it, 0, tab);
Parcel :: struct(T: Type, capacity: u64) {
    value: T;
        .{ x = 1920, y = -200, width = 1280, height = 720, scale = 2 },
    ];
    words: [2] u32;
    p := words.data;
        Simp.set_shader_for_color();
    input_button_states[cast(int) key] = .DOWN;
begins_with :: (s: string, prefix: string) -> bool {
buf :: (n: s64) -> Type #compile_time {
    return #dynamic_specialize Buf(n = n * 2);
    literal = .{};
#load "support/x11-fixtures.jai";

window: Window_Type;
    rgba: [16] u8;
    for 0..15 rgba[it] = cast(u8) (it * 16);
    for *component it.* = #char "a";
#import "Basic";
C :: #import "Shared_Memory_Channel";
twice :: (x: $T) -> T #modify {
    I.update(true);
    grown := I.create_report();
    calls += 1;
    return .{ bits };
}
    assert(x == 4, "wraps without the check");
#import "Sound_Player";

released: int;
        over = true;

        exchange(*connection, 100_000);
move :: (using p: *Pt, dx: int) {
    x += dx;
    for line: lines {
        if line.count == 0 continue;
    values: [] u64;

    array_resize(*values, 3);
    if args.count > 1 {
        allocation := D.allocator_proc(.ALLOCATE, 4, 0, null, one);
TARGET :: #string JAI
#import "Basic";
    check(found && match.start == 3, "find goes on to the next character boundary");
    state: G.Text_Input_State;
    bytes := alloc_string(state.MAX_BUFFER_SIZE + 1);
#import "String";
#import "File_Utilities";
P :: #import "Process";
    assert(type_info(int) == type_info(s64), "equal types share a record");
    I.init_runtime();
    I.zones[0].initted = true;
    free_buffers(*builder);

    print_to_builder(*builder, "%", 1);
    small: u8 = 7;
    large: s64 = 8;
    assert(thread_init(*thread, worker));
    thread.data = *value;
    thread_start(*thread);
        doc, error := parse_toml(it);
        assert(error.kind == .NONE, error.message);
    call := cast(*Code_Procedure_Call) block.statements[0];
        array_add(*result, it);
    f: float32 = cast(float32) cast(u64) U;
    p.get_mouse_pointer_position = mouse;
    }

    return count;
    parsed: Parsed;
    found: bool;
Holder :: struct(Elem: Type) {
    storage: *Elem;
Node :: struct {
    index: s64;
    next: *Node;
            model[i] = false;
        } else if op == 2 {
#import "Basic";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true);
    assert(late, "the type table contains a polymorph instance");
    low, high := enum_range(Choice);
#import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);
    check(text == "hello text", "no stray answer from the timed out request: %", text);
    push_allocator(temp);
    window := create_window(200, 150, name);
fallback :: (name: string) {
    if name == {
    seen := NewArray(slots, bool);

    defer array_free(seen);
exported_here :: 1;

#scope_file
        exit(1);
    }
    unlock(*mutex);
    return 0;
}
    H.start_file(*handler, "required", "text-handler-missing.txt");
    context.logger = previous;
    first := Source_Code_Location.{ "original-assert.jai", 12, 7 };
    same := first;
    x := 100;
libc :: #library,system "c";

#import "internal/libc";
    address := *p[0];

    values[1] = 13;
    data, valid := F.read_entire_file(filename);
    if text.count > 0 {
        last := text[text.count - 1];
    fresh.output_executable_name = "never_written";
    write_string("still running\n", to_standard_error = true);
    items: [3] int;
    handle: *void;
    count := 7;
    assert(assigned == 2, "a #must result assigned to a variable, or passed in a macro argument");
    through();
    print("% % % %
#import "File";
#import "Random";
#import "Thread";
    if code return true;
    return false;
}
    assert(partly.kept == 12, "a member with a default keeps it beside an uninitialized one");
        expected := seconds_to_apollo(count);
native_size :: (record: u32) -> u64 #foreign probe "binding_imgui_size";
    for 1..10000 {
    quick_sort(names, compare_strings);
        log_error("Could not divide.\n");
        return;
    }
}
operator == :: (a: Vector, b: Vector) -> bool {
    return a.x == b.x && a.y == b.y;
    for split(content, "\n") {
#run {
    root := compiler_get_nodes(#code {
        a, b := pair(1);
    bytes: [4] u8 = .[1, 2, 3, 4];
    input: Rng;
    assert(takes_u8(200) == 200, "an integer constant becomes the parameter's type");
    });
    assert(total == 3);
    #insert #run generate();

    assert(first == 7);
}

count_write :: (mode: Allocator_Mode, size: s64, old_size: s64, memory: *void, data: *void) -> *void {
    compiler_begin_intercept(w);
    add_build_string(WITH_IMPORT, w);
    message := compiler_wait_for_message();
            case .KEYBOARD; print("key % %\n", cast(u32) it.key_code, it.key_pressed);
#import "Math";
#import "POSIX";
    text := tprint("%", formatStruct(P.{ 1, 2 }, use_long_form_if_more_than_this_many_members = -1));
            assert(complete.error_code == .NONE);
    assert(starts_with("-x", "-"));
describe :: (value: int, width: int) {
    make_directory_if_it_does_not_exist(folder, true);
}

#import "Hash_Table";
    #assert type_of(p) == s64;
    using State :: enum {
    };

    return result;
failures := 0;

check :: (condition: bool, what: string, loc := #caller_location) {
    right := 2;
    fill_input :: (data: *u8, count: s64) {
lock_mutex :: (x: s32) -> s32 #c_call {
    push_context {
    if (info.common_flags & .ERROR) != 0 reports += 1;
}
    thread_is_done(*thread, -1);
    thread_deinit(*thread);
        append(*builder, "; and then nothing");
        if event.kind == .TYPECHECKED for tc: (cast(*Message_Typechecked) event).procedure_bodies {
            body := tc.expression;
}

copy_bytes :: (source: [] u8) -> [] u8 {
        now := current_time_consensus();
    x, y: int;
}
        length, _ := string_to_int(fields[1]);
    print("% %\n", success, string.{ count, buffer.data });
    total := 0;
    for numbers total += it;
        update_window_events();
        clear_render_target(0, 0, 0, 1);
a line that is no error
big_file_path: string;
for_expansion :: (a: *A, body: Code, flags: For_Flags) #expand {
    for i: 0..a.x.count - 1 {
D :: #import "Debug"(USE_GRAPHICS = false);

libc :: #system_library "c";
#load "../module.jai";
    context.allocator = heap;
    reset_temporary_storage();
    has_end: bool;
    end: float64;
    instant: s32;
    check(other != null && other_samples == 0);
    pointer := size_of(*u8);
    x: int;
    name: string;
    assert(triple(n) == 6, "a procedure of the scope may also be called before its declaration");
    assert(values.count == 1 && values[0] == 1);
        if !it continue;
        print("%: %\n", it_index, it);
}

main :: () {}


    exit(cast(s32) program_result());
        for events_this_frame {
            if it.type == .QUIT quit = true;
#import "Window_Creation";
#import "Input";
#import "File";
    assert(false, "unreachable");
    value := builder_to_string(*builder);
#import "Compiler";

#run {
capture :: (message: string, data: *void, info: Log_Info) {
    assert(message.count > 0 && data == null);
            if message.kind == .COMPLETE break;
        }
    }
    contents: [..] u8;
fall :: (n: int) -> int {
    result := 0;
slow_worker :: (thread: *Thread) -> s64 {
    sleep_milliseconds(20);
    found, first, rest := split_from_left(s, #char "\n");
    w := compiler_create_workspace();
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
printed :: (code: Code) -> string {
    builder: String_Builder;
    data := cast(*u8) alloc(64);

    defer free(data);
reachable :: () -> bool {
    #if OS == .WINDOWS {
        stack.count += 1;
    }
}
F :: #import "Extensions/File";
    print("%\n", first);

    for 0..2;
    } else {
        args := get_command_line_arguments();
    }

    array_add(*maybe, 2);
}

parse_int :: (text: string) -> int {
    text, ok := read_entire_file(path);

    if !ok {
    found := false;

    while true {
#import "Basic";
#import "String";
Bag :: struct {
    count: int;
    assert(ok);
    return value;
main :: () {
    print("ok\n");
}


#import "Basic";

main :: () {


#import "Basic";

main :: () {
    print("Hello, world!\n");
}


`.replaceAll('\n\n\n', '\n\0');

// How far to trust each guess, one letter each. tools/browser/train_playground_link.ts wrote them.
export const WEIGHTS =
  'WSaSUYOUVOSTUVWSUVSSVQSUSUVUVWTUURSVTUXSWVTVXTVWVVXTXWSVWSTUNSSWVSaVSUVVYYYYYYYQROaNVMTVQaXT' +
  'QVVXXTaSVYOSVUaTNSXWTYSXNZSTSXTQZYfXeSOTVYUYbWgWWVRZPZUdfQUcVaQWUUTVTUVUVWYVOVbbZRSMROOMQWTP' +
  'STRNOQRJMRRWSTRMKQOIKOPVUaYYUVWYZbbddgh';
