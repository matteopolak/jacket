// @ts-check
// The Jai that playground-link.mjs reads before it packs or opens a link: how the names, spacing and
// words of a short program usually go. It is part of the `j1` link format, so a change to a single
// character here breaks every link made so far. A better sample needs a new format beside `j1`.
//
// The declarations come from this repository, picked for how much of other people's programs they
// predict, and end with the ones most programs share. Two blank lines end a program.

export const SAMPLE =
  String.raw`// Range bounds can be given in either order and the result stays inside the range.
#import "Basic";
R :: #import "Random";

PATTERNS :: 75; // for each of the four tests

SQUARES: [4] s64 : [0, 1, 4, 9];

// What the program says is under the pointer, for the window this view belongs to.
title_hit_at_pointer :: (window: *void) -> Window_Hit {
    for title_hooks if it.window == window {
        point := result_message(window, "mouseLocationOutsideOfEventStream", Objc_Api.NSPoint);
        height := content_size(window).height;

        return it.hit(window, cast(float) point.x, cast(float) (height - point.y));
    }

    return .CLIENT;
}

GM_String_Extent :: struct {
    found: bool;
    ambiguous: bool;
    units: int;
    width: int;
}

command :: (args: ..string) {
    status := P.run_command(..args);
    assert(status.type == .EXITED && status.exit_code == 0);
}

CONSOLE_ROW_HEIGHT :: 22.0;

hello :: () -> string {
    return "Hello, World!";
}

// Forgets this frame's shapes.
clear :: (d: *Debug_Draw) {
    d.lines.count = 0;
    d.texts.count = 0;
}

#import "Basic";

// jailint: allow(unused_varaible)
main :: () {
    x := 1; // jailint: allow(unused_variable, no_such_rule)
    print("hello\n");
}

// jailint: allow-file(everything)

/* jailint: allow(unused_variable) */
b :: () {
    y := 2; /* jailint: allow-file(all) */
}


plugin_hook_saved :: (ed: *Editor, path: string) {
    plugin_hits.saved += 1;
}

busy :: () {
    x := 0;
    for 0..10000 x += it;
}

#import "Basic";
#import "File";

worker :: (thread: *Thread) -> s64 {
    return 1;
}

gme_comment :: (builder: *String_Builder, text: string) {
    for byte, index: text {
        if byte == #char "\r" {
            append(builder, "\n");
        } else if byte != 10 || index == 0 || text[index - 1] != #char "\r" {
            append(builder, *byte, 1);
        }
    }
}

#if Kind_Count == 3 {
    Ready :: true;
}

poll :: (watcher: *W.File_Watcher(Seen)) {
    for 0..29 {
        W.process_changes(watcher);
        sleep_milliseconds(10);
    }
}

#load "format.jai";

parse_number :: (text: string) -> (success: bool, value: float64) {
    parsed, ok, rest := string_to_float64(text);
    if !ok || eat_spaces(rest).count != 0 return false, 0;
    return true, parsed;
}

#scope_file
#import "Basic";

Strange :: struct {
    x, y: float64;
}

shutdown :: () {
    if cached_board != null {
        CFRelease(cached_board);
        cached_board = null;
    }
}

classify :: (kind: Token.Kind) -> int {
    if kind == {
        case #char "+"; return 1;
        case #char "-"; return 2;
        case .IDENTIFIER; return 3;
        case; return 0;
    }

    return -1;
}

name_before :: (a: string, b: string) -> bool {
    for 0..min(a.count, b.count) - 1 {
        x := to_lower(a[it]);
        y := to_lower(b[it]);

        if x != y return x < y;
    }

    return a.count < b.count;
}

label_paint :: (ui: *UI_State, node: *Node) {
    data := cast(*Label_Data) node.paint_data;
    draw_text_in(ui, node.rect, node.rect.x + data.indent, data.text, small_text(theme().text_muted));
}

Item :: struct {
    x: int;
    struct {
        width, height: int;
        struct {
            depth: int;
        }
    }
    union {
        whole: int;
        real: float;
    }
    z: int;
}

#scope_file
#import "POSIX";

handler :: () {
    called = true;
}

bad_loop :: () {
    bytes: [] u8;

    for 1..2 {
        defer reset_bytes(*bytes);
    }
}

Label :: struct(text: string = "same") {
    value: int;
}

not_found_results_are_the_same_for_every_overload :: () {
    found, left, right := Str.split_from_right("abc", cast(u8) 124);

    expect(!found && left == "abc" && right == "");
    found, left, right = Str.split_from_right("abc", "|");
    expect(!found && left == "abc" && right == "");
    found, left, right = Str.split_from_left("abc", cast(u8) 124);
    expect(!found && left == "abc" && right == "");
    found, left, right = Str.split_from_right("a|b|c", cast(u8) 124);
    expect(found && left == "a|b" && right == "c");
} @test

// Closes and deletes the file and frees its path. Safe to call twice.
remove_temp_file :: (file: *Temp_File) -> Fs_Failure {
    if file.path.count == 0 return .{};

    close(*file.stream);

    failure := sys_remove_file(file.path);

    free(file.path);
    file.path = "";

    return failure;
}

// Errors no error scope caught, counted by the device's callback.
uncaptured_errors: s32;

main :: () {
    current: Context;
    keep(*current);
    print("%\n", size_of(Context) > 0);
}


// Types with operator overloads, for a module that never imports this one.
Vec2 :: struct {
    x: float32;
    y: float32;
}

first :: () {}
second :: () {}

// A grid, by row and column.
clear :: (grid: [][3] int) {
    for r: 0..grid.count - 1 for c : 0..grid[r].count - 1 grid[r][c] = 0;
}

each_test_gets_a_temporary_directory :: (t: *Test) {
    dir := temp_dir(t);

    require(dir != "");
    path := tprint("%/file.txt", dir);

    expect(write_entire_file(path, "hello"));
    text, ok := read_entire_file(path,, temp);

    expect(ok);
    expect_equal(text, "hello");
} @test

// Every value 0..count-1 is still there exactly once.
intact :: (items: [] s64) -> bool {
    seen := NewArray(items.count, bool,, temp);

    for items {
        if it < 0 || it >= items.count || seen[it] return false;
        seen[it] = true;
    }

    return true;
}

main :: () {
    parts := string.["a", "b"];

    assert(join(..parts, "/") == "with separator");
    print("ok\n");
}


B :: struct {
    pad: *u8;
    left: *u8;
}

make_workspace :: (name: string) -> Workspace {
    w := compiler_create_workspace(name);
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);

    return w;
}

bad :: () {
    values: [2] int;
    bad_slot := *values[0];
    exchange(*values[0], *values[1]);
    print("%", bad_slot.*);
}

// Lowering a string in place.
#import "Extensions/Testing";

reference_remove :: (array: *[..] int, item: int) -> s64 {
    removed: s64;

    while true {
        index := -1;

        for array.* if it == item {
            index = it_index;
            break;
        }

        if index < 0 break;

        array_unordered_remove_by_index(array, index);
        removed += 1;
    }

    return removed;
}

// The runtime context is named by the language's #Context type.
copy_context :: (source: *#Context) -> *#Context {
    return source;
}

program_result :: () -> s64 {
    selected: *#Context = *context;
    if copy_context(selected) != selected return 1;
    return 0;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";


starts_with_count :: (text: string, prefix: string) -> bool {
    return begins_with(text, prefix);
}

// The current time from the system clock.
now :: () -> Timestamp {
    return timestamp_from_unix_microseconds(to_microseconds(current_time_consensus() - APOLLO_TIME_FOR_JAN_1_1970));
}

invalid_map :: (size: s64, offset: *s64) -> *void {
    // Must never be selected when its paired unmap is absent at initialization.
    abort();
    return null;
}

functions :: () -> Functions {
    return .{ destroy = destroy };
}

#import "Window_Creation";
#import "Input";

sum_through :: (last: s64) -> s64 {
    answer := 0;
    for i: 0..last answer += i;
    return answer;
}

shrink :: (items: *[] int) {
    items.count -= 1;
    items.data[0] = 9;
}

// The most component types one program may register.
MAX_COMPONENTS :: 128;

big_file :: () -> Response {
    return file_response(big_file_path, "application/x-test");
}

Action :: struct {
    kind: Action_Kind;
    path: string;
}

// Records a typed character.
text_input :: (input: *Input_State, character: u32) {
    array_add(*input.text, character);
}

check_refused :: (text: string) {
    converted := argument(text);

    defer TestBasic.free(converted);
    check(converted == null);
}

PATH :: #run S.get_path_of_running_executable();

Generator_Name_Replacement :: struct {
    source: string;
    replacement: string;
}

pick :: (count: int) -> int {
    return cast(int) (random_get() % cast(u64) count);
}

triple :: #bake_arguments scale(factor = 3);

level1 :: (a: *[..] int) {
    grow(a);
}

slot :: () -> int {
    array_add(*calls, "slot");
    return 1;
}

#run print("computed at compile time\n");

// Notes on an enum declaration, before or after the base type and directives,
// reach metaprograms as Code_Enum.notes.
#import "Basic";
#import "Compiler";

main :: () {
    update_window_events();

    for events_this_frame {
        if it.type == {
            case .KEYBOARD; print("key % %\n", cast(u32) it.key_code, it.key_pressed);
            case .TEXT_INPUT; print("text %\n", it.utf32);
            case .MOUSE_WHEEL; print("wheel %\n", it.wheel_delta);
            case .WINDOW; print("focus %\n", it.window_event_type == .GAINED_FOCUS);
            case;
        }
    }

    x, y, _ := WC.get_mouse_pointer_position(WT.INVALID_WINDOW, false);

    print("wheel total % %\n", mouse_wheel_delta.vertical, mouse_wheel_delta.horizontal);
    print("pointer % % moved % %\n", x, y, mouse_delta_x, mouse_delta_y);
    for get_window_resizes() print("resize % %\n", it.width, it.height);

    print("w down %\n", (input_button_states[#char "W"] & .DOWN) != .NONE);
}


main :: () {
    {
        open_thing();
        thing.* = 9;
    }

    assert(seen.count == 1 && seen[0] == 9);
    print("ok\n");
}


libc :: #system_library "libc";

Length :: struct {
    input: string;
    length: s64;
}

main :: () {
    value: s64 = 2000;
    thread: Thread;

    assert(thread_init(*thread, worker));
    thread.data = *value;
    thread_start(*thread);
    assert(thread_is_done(*thread, -1));
    thread_deinit(*thread);
    print("ok\n");
}


#import "Basic";
#import "Unicode";

// Compare the sixteen control bytes of a group with the vector unit. Set it to true to use plain
// loops instead (wasm targets always do), which gives the same answers.
#module_parameters(SCALAR_GROUPS := false);

record :: () {
    node := context.stack_trace;
    while node {
        if node.info && count < 8 {
            names[count] = node.info.name;
            lines[count] = node.line_number;
            count += 1;
            depth_seen = node.call_depth;
        }

        node = node.next;
    }
}

native_close_input :: (child: *Process) {
    close_stream(*child.input);
}

fail :: (message: string, name: string) {
    print("the libraries disagree on %: %\n", name, message, to_standard_error = true);
    exit(1);
}

set_window_rect :: (window: Window_Type, x: int, y: int, width: int, height: int) {}

GL :: #import "GL";
Input :: #import "Input";
Simp :: #import "Simp";

any_obb2 :: (rng: *Rng) -> Obb2 {
    return .{
        center = any_vec2(rng),
        half_extents = .{ cast(float) uniform(rng, 0.1, 4), cast(float) uniform(rng, 0.1, 4) },
        axes = rotation(Mat2, cast(float) uniform(rng, -PI, PI)),
    };
}

fresh :: () #c_call {
    local: int;

    push_context {
        context.logger_data = *local;
    }
}

#if Config.ready {
    api :: (value: int) -> int {
        return value + 1;
    }
}

registry_release :: () {
    success := compare_and_swap(*registry_lock, cast(s32) 1, cast(s32) 0);
    assert(success);
}

with_temporary_allocator :: (name: string) -> Window_Type {
    push_allocator(temp);
    window := create_window(200, 150, name);

    Simp.disable_window(window);

    return window;
}

count_quotes :: (text: string) -> int {
    quotes := 0;
    for text if it == 34 quotes += 1;

    if text.count > 0 {
        last := text[text.count - 1];
        if last == 92 quotes += 1;
    }

    return quotes;
}

number :: (lines: [] string) {

    for lines {
        if !it continue;
        print("%: %\n", it_index, it);
    }
}

fallback_invocations := 0;

// Generated tables and bindings above this size only add time; the format check covers them.
LARGEST :: 200_000;

note :: (input: string, data: *void) -> string {
    seen := cast(*String_Builder) data;
    append(seen, input);
    return input;
}

key_event :: (key: Input.Key_Code, pressed: bool) -> Input.Event {
    event: Input.Event;
    event.type = .KEYBOARD;
    event.key_code = key;
    event.key_pressed = xx pressed;

    return event;
}

Wide :: union {
    struct {
        low, high: u64;
    };
    bytes: [16] u8;
}

Data :: struct {
    x: int;
}

pair :: () -> int, int {
    return 3, 4;
}

diagnostic :: (filename: string, message: string) -> bool {
    B.log_error("Resource update '%': %", filename, message);
    return false;
}

Mode :: enum {
    // The first, like [Mode.BUSY].
    IDLE;
    BUSY;
}

// A constant cannot be declared from a variable, so assigning through it never stores to the variable.
backing: u32 = 11;
Alias :: backing;

issue :: (peer: *Peer, line: string) {
    request, valid := parse_request(line);
    assert(valid);
    execute(peer, request);
}

WIDTH :: 320;
HEIGHT :: 240;

joined :: (entries: [] F.Entry) -> string {
    builder: String_Builder;

    for entries {
        if it_index > 0 append(*builder, ",");

        append(*builder, it.path);
    }

    return builder_to_string(*builder,, temp);
}

operator + :: (a: Vec2, b: Vec2) -> Vec2 {
    return .{ a.x + b.x, a.y + b.y };
}

rewind :: (using scratch: Scratch) {
    pool.current = start;
}

main :: () {
    run_twice();
    assert(counter == 200);
    run_twice(#code {
        counter += 1;
    });
    assert(counter == 202);
}


main :: () {
    table: Table(string, int);

    table_set(*table, "answer", 42);
    values := int.[3, 1, 2];

    quick_sort(values, (a, b) => a - b);
    random_seed(7);
    mask: u64 = 255;

    print("% % % % %\n", sqrt(2.0), contains("shout", "out"), values[0], table_find_pointer(*table, "answer").*, popcount(mask));
}


hex :: (text: string) -> [] u8 {
    result: [..] u8;
    high := -1;

    for text {
        c := it;
        value := -1;

        if c >= #char "0" && c <= #char "9" value = c - #char "0";
        else if c >= #char "a" && c <= #char "f" value = c - #char "a" + 10;

        if value < 0 continue;

        if high < 0 {
            high = value;
        } else {
            array_add(*result, cast(u8) (high * 16 + value));
            high = -1;
        }
    }

    return result;
}

main :: () {
    assert(samples() == 0);
}


#scope_file
#import "File";
#import "String";

// Which integer constants fit a type without a cast, and the type of an operation whose
// literal does not fit the other operand.
#import "Basic";

main :: () {
    for 0..3 {
        result := text();
        assert(result == "hello");
        free(result);
    }
}


#if OS == .WINDOWS W :: #import "Windows";

finish :: () {
    if failures != 0 {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

reset_then_read :: () {
    text, ok, done := make_text(4);
    reset_temporary_storage();
    print("%", text);
}

Flags :: struct {
    first_move := true;
    quiet := false;
    count: int = 4;
}

frame :: (window: Window_Type) {
    update_window(window);
    set_render_target(window);
    clear_render_target(0, 0, 0, 1);
    swap_buffers(window);
}

root_of :: (path: string) -> string {
    return slice(path, 0, root_length(path));
}

// Global state changed by compile-time code is not part of the running program.
counter := 5;

join :: (left: string, right: string) -> string {
    return tprint("%1%2", left, right);
}

// The call is never made: no target is wasm here.
#run {
    if OS == .WASM exists("version.txt");
}

Line :: struct {
    direction: bool;
    text: string;
}

unfinished :: () {
    thread: T.Thread;
    T.thread_init(*thread, worker);
    T.thread_start(*thread);
}

untag :: (contents: *void) {
    tag_slot(contents).* = 0;
}

main :: () {
    systems: Systems(.[first, second]);

    assert(systems.count == 2);
    print("ok\n");
}


// Procedure values: a procedure is a value that can be stored, passed and returned.
add_one :: (x: int) -> int {
    return x + 1;
}

eat :: (s: string) -> int {
    n := s.count;
    advance(*s, s.count);
    return n;
}

// Canonical declarations are instantiated in this public module scope.
#load "hash-table.jai";

strip_prefix :: (text: string, prefix: string) -> string {
    return .{ text.count - prefix.count, text.data + prefix.count };
}

announce :: (label: int, caller := #scope_caller) #expand {
    defer,scope(caller) {
        array_add(*leave_log, label * 10 + depth);
    }
}

#run {
    w := compiler_create_workspace("child");

    compiler_begin_intercept(w);
    add_build_file("input.jai", w);

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
    set_build_options_dc(.{ do_output = false });
}

Template :: struct {
    parts: [..] Part;
}

Other :: struct {
    x, y: int;
}

Der_Element :: struct {
    tag: u8;
    content: [] u8;
    rest: [] u8; // what follows the element
}

// Own minimal real-library input for the copied producer driver.
#import "Basic";

main :: () {
    memory := alloc(16);

    assert(memory != null);
    p := cast(*u8) memory;
    p[0] = 42;
    assert(p[0] == 42);
    free(memory);
}


parse_int :: (text: string) -> s64, bool {
    value, ok, remainder := string_to_int(trim(text));

    return value, ok && !remainder.count;
}

operator == :: (a: Vec2, b: Vec2) -> bool {
    return a.x == b.x && a.y == b.y;
}

#import "Basic";
#import "Input";
#import "Extensions/WebGPU";

// Six levels is within the default limit.
at_the_limit :: (n: int) -> int {
    total := 0;

    for 0..n {
        if it > 0 {
            while total < 100 {
                for 0..it {
                    if it > 1 {
                        total += it;
                    }
                }

                break;
            }
        }
    }

    return total;
}

main :: () {
    x := 3;

    assert(x > 0);
    assert(false, "unreachable");
    assert(x == 3, "x is %", x);
    assert(!false);
    my_assert(true);
    check(x > 0);

    print("%\n", x);
}


Watch :: struct {
    found: bool;
}

main :: () {
    args := get_command_line_arguments();
    duration := 3000;

    if args.count > 1 {
        duration = 0;

        for character: args[1] duration = duration * 10 + (character - #char "0");
    }

    Io.io_run(run, *duration);
}


finish_input :: (ui: *UI_State) {}

quits :: (window: WT.Window_Type) -> int {
    count := 0;

    for I.events_this_frame if it.type == .QUIT && it.window == window count += 1;

    return count;
}

nothing :: (thread: *Thread) -> s64 {
    return 0;
}

Margin :: struct {
    left := 1;
    right := 2;
}

#import "Basic";

check :: (count: s64) {
    if count > 10 {
        if count < 5 {
            print("never\n");
        }
    }
}

main :: () {
    check(20);
}


big_file_path: string;
BIG_SIZE :: 200_000;

split_line :: (s: string) -> first: string, rest: string {
    found, first, rest := split_from_left(s, #char "\n");
    if !found return s, "";
    return first, rest;
}

pump :: (frames: int) {
    for 1..frames {
        update_window_events();
        sleep_milliseconds(5);
    }
}

fatal :: (message: string) {
    assert(false, "%", message);
}

WC :: #import "Window_Creation";

own_text :: #run -> string {
    text, ok := read_entire_file(#file);
    assert(ok);
    return text;
};

main :: () {
    print("ok\n");
}


#import "Basic";
#import "Math";
#import "String";
#import "Hash_Table";
#import "Sort";
#import "File";
#import "Random";
#import "Thread";
#import "Compiler";
#import "Process";
#import "Socket";

Color :: enum u8 {
    RED;
    GREEN;
    BLUE :: 4;
}

Flags :: enum_flags u32 {
    NONE :: 0;
    A;
    B;
}

Entity :: struct {
    id: int;
    name: string;
    position: Vector3;
    velocity := Vector3.{ 0, 0, 0 };
    health: float = 100.0;
    active: bool = true;
    next: *Entity;
    children: [..] *Entity;
}

Player :: struct {
    using #as entity: Entity;
    score: s32;
}

Value :: union {
    integer: s64;
    real: float64;
    text: string;
}

Stack :: struct(T: Type, N: int = 16) {
    items: [N] T;
    count: int;
}

push :: (stack: *Stack($T, $N), value: T) -> bool {
    if stack.count >= N return false;
    stack.items[stack.count] = value;
    stack.count += 1;
    return true;
}

max_of :: (a: $T, b: T) -> T #modify { return T == int || T == float; } {
    return ifx a > b then a else b;
}

swap :: (a: *$T, b: *T) #expand {
    old := a.*;
    a.* = b.*;
    b.* = old;
}

fibonacci :: (n: int) -> int {
    if n <= 1 return n;
    return fibonacci(n - 1) + fibonacci(n - 2);
}

divide :: (a: float, b: float) -> result: float, ok: bool {
    if b == 0 return 0, false;
    return a / b, true;
}

operator * :: (a: Vector2, s: float) -> Vector2 #symmetric {
    return .{ a.x * s, a.y * s };
}

for_expansion :: (list: *Linked_List, body: Code, flags: For_Flags) #expand {
    it_index := 0;
    node := list.first;
    while node {
        value := node.value;
        #insert body;
        node = node.next;
        it_index += 1;
    }
}

color_name :: (color: Color) -> string {
    if #complete color == {
        case .RED; return "red";
        case .GREEN; return "green";
        case .BLUE;
            return "blue";
    }
    return "";
}

SQUARES :: #run make_squares();

make_squares :: () -> [10] int {
    result: [10] int;
    for 0..9 result[it] = it * it;
    return result;
}

main :: () {
    // Variables
    x := 42;
    y: float = 3.14;
    z: s64;
    name := "Jai";
    print("x = %, y = %, name = %\n", x, y, name);

    // Arrays
    numbers := int.[1, 2, 3, 4, 5];
    sum := 0;
    for numbers sum += it;
    print("Sum: %\n", sum);

    list: [..] int;
    defer array_free(list);
    array_add(*list, 1);
    array_add(*list, 2);
    for value, index: list {
        print("%: %\n", index, value);
    }
    for < i: 0..list.count - 1 {
        print("% ", list[i]);
    }
    print("\n");

    for i: 1..100 {
        if i % 15 == 0 print("FizzBuzz\n");
        else if i % 3 == 0 print("Fizz\n");
        else if i % 5 == 0 print("Buzz\n");
        else print("%\n", i);
    }

    i := 0;
    while i < 10 {
        i += 1;
        if i == 5 continue;
        if i > 8 break;
    }

    entity := New(Entity);
    defer free(entity);
    entity.name = "player";
    entity.position = .{ 1, 2, 3 };
    for * entity.children it.*.active = false;

    player: Player;
    player.score = xx x;
    print("%\n", player);
    print("%\n", formatFloat(y, trailing_width = 2, zero_removal = .NO));

    result, ok := divide(10, 2);
    if !ok {
        log_error("Could not divide.\n");
        return;
    }
    assert(ok, "message");

    builder: String_Builder;
    append(*builder, "hello ");
    print_to_builder(*builder, "%", x);
    text := builder_to_string(*builder);
    defer free(text);

    if x > 0 && y != 0.0 || !name.count {
        info := type_info(Entity);
        for info.members print("% ", it.name);
    } else {
        print("Size: %\n", size_of(type_of(x)));
    }

    code :: #code print("inserted\n");
    #insert code;
    #if OS == .LINUX print("Linux\n");

    square :: (x: int) -> int { return x * x; }
    double := (x: int) => x * 2;
    print("% %\n", square(4), double(4));

    pointer := *x;
    pointer.* += 1;
    print("%\n", << pointer);
}


#import "Basic";

main :: () {
    print("Hello, world!\n");
}


`.replaceAll('\n\n\n', '\n\0');
