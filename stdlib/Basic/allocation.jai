// Allocates `size` bytes with `allocator`, the context allocator by default, and returns a pointer to them. The bytes
// are not cleared. Give them back with `free`. Prefer `New` or `NewArray` when you know the type.
//
// ```jai
// memory := cast(*u8) alloc(16);
// defer free(memory);
// memory[0] = 7;
// assert(memory[0] == 7);
// ```
// Sources: [@jblow-2020-12-06-q-programming-language-users, 0:30:02], [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:25:38], [@jblow-clips-2026-09-10-jonathan-blow-solving-dependency-hell-memory, 0:13:03]
alloc :: (size: s64, allocator := context.allocator) -> *void {
    assert(size >= 0);
    return allocator_call(allocator, .ALLOCATE, size, 0, null);
}

// What the allocator `b` can do (its `Allocator_Caps`) and its name.
// Sources: [@gufnz/jaimodules-bucket_allocator, tests.jai:13], [@kolin63/the_way_to_jai, examples/21/21.3_allocators_check.jai:43], [@ivo-balbaert/the_way_to_jai, examples/21/21.3_allocators_check.jai:43]
get_capabilities :: (b: Allocator) -> (caps: Allocator_Caps, name: string) {
    name: string;
    flags := b.proc(.CAPS, 0, 0, *name, null);
    return cast(Allocator_Caps) cast(u64) flags, name;
}

// Gives `memory` back to the context allocator. It must come from `alloc`, `New`, `realloc` or another procedure that
// allocates with the context allocator, and must not be freed twice. Don't rely on freeing a null pointer.
//
// ```jai
// number := New(int);
// free(number);
// ```
// Sources: [@jblow-stream-2019-09-04-game-pro-gramming, 1:55:50], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 1:26:45], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 3:04:49]
free :: (memory: *void) {
    allocator_call(context.allocator, .FREE, 0, 0, memory);
}

// Gives `memory` back to `allocator`, which must be the one it came from.
//
// ```jai
// memory := alloc(16, context.allocator);
// free(memory, context.allocator);
// ```
// Sources: [@jblow-stream-2019-09-04-game-pro-gramming, 1:55:50], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 1:26:45], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 3:04:49]
free :: (memory: *void, allocator: Allocator) {
    allocator_call(allocator, .FREE, 0, 0, memory);
}

// Resizes a block from `alloc` to `size` bytes and returns the block, which may have moved. `old_size` is the size it has
// now. The first `min(size, old_size)` bytes are kept.
//
// ```jai
// memory := cast(*u8) alloc(4);
// memory[0] = 42;
// memory = cast(*u8) realloc(memory, 64, 4);
// defer free(memory);
// assert(memory[0] == 42);
// ```
// Sources: [@sogocze/jai_yyjson, wrapper.jai:812], [@weirdbirds/jay_ecs, archetype.jai:46], [@isomorphic-tech/jai-tree-sitter, tests/test.jai:23]
realloc :: (memory: *void, size: s64, old_size: s64) -> *void {
    assert(size >= 0 && old_size >= 0);
    return allocator_call(context.allocator, .RESIZE, size, old_size, memory);
}

// Resizes a block that belongs to `allocator`, as the version without one does for the context allocator.
//
// ```jai
// memory := alloc(4, context.allocator);
// memory = realloc(memory, 64, 4, context.allocator);
// free(memory, context.allocator);
// ```
// Sources: [@sogocze/jai_yyjson, wrapper.jai:812], [@weirdbirds/jay_ecs, archetype.jai:46], [@isomorphic-tech/jai-tree-sitter, tests/test.jai:23]
realloc :: (memory: *void, size: s64, old_size: s64, allocator: Allocator) -> *void {
    assert(size >= 0 && old_size >= 0);
    return allocator_call(allocator, .RESIZE, size, old_size, memory);
}

// Frees the memory a string points to. The string must have been allocated with the context allocator in effect now, for
// example by `alloc_string`, `copy_string` or `sprint`. Never free a string literal, a slice of another string or a string
// from temporary storage.
//
// ```jai
// s := sprint("%-%", 1, 2);
// assert(s == "1-2");
// free(s);
// ```
// Sources: [@jblow-stream-2019-09-04-game-pro-gramming, 1:55:50], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 1:26:45], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 3:04:49]
free :: inline (s: string) {
    free(s.data);
}

// A string of `count` bytes in newly allocated memory, with `allocator`, the context allocator by default. The bytes are not
// cleared, so write all of them before reading. Free it with `free`. With a `count` of 0 the string is
// empty and may have no data.
//
// ```jai
// s := alloc_string(3);
// defer free(s);
// memcpy(s.data, "abc".data, 3);
// assert(s == "abc");
// ```
// Sources: [@tsoding/markut, jai/modules/jaison/module.jai:179], [@nulldonut/tm, modules/id/module.jai:62], [@jai-toolbox/assets, module.jai:149]
alloc_string :: (count: int, allocator := context.allocator) -> string {
    memory := alloc(count, allocator);
    assert(memory != null || count == 0);
    return .{ count, cast(*u8) memory };
}

// A copy of `s` in newly allocated memory, with the context allocator. Free it with `free`. Use
// `copy_temporary_string` for a copy that needs no freeing.
//
// ```jai
// original := "text";
// copy := copy_string(original);
// defer free(copy);
// assert(copy == original && copy.data != original.data);
// ```
// Sources: [@jblow-2017-07-21-animation-control-3, 1:54:07], [@jblow-2017-08-04-slideshow-program-part-2-input-handling, 0:07:06], [@demonkingswarn/dix, module.jai:145]
copy_string :: (s: string) -> string {
    result := alloc_string(s.count);
    memcpy(result.data, s.data, s.count);
    return result;
} @UseResult

// A string that views `length` bytes at `s`, without copying them. Nothing is allocated, so the string
// is valid as long as the bytes are.
//
// ```jai
// bytes := "hello".data;
// view := to_string(bytes, 4);
// assert(view == "hell");
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:09:07], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:08:19]
to_string :: inline (s: *u8, length: s64) -> string {
    return .{ length, s };
}

// A string that views the bytes of `c_string` up to the first zero byte, or all of them when there is none.
// The bytes are not copied.
//
// ```jai
// buffer: [8] u8;
// buffer[0] = #char "h";
// buffer[1] = #char "i";
// assert(to_string(buffer) == "hi");
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:09:07], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:08:19]
to_string :: (c_string: [] u8) -> string {
    i: s64 = 0;
    while i < c_string.count && c_string[i] != 0 i += 1;
    return .{ i, c_string.data };
}

// A copy of `s` in newly allocated memory, followed by a zero byte, for passing to C. It is allocated with
// the context allocator; free it with `free`. A zero byte inside `s` ends the string for the C side.
//
// ```jai
// c := to_c_string("abc");
// defer free(c);
// assert(c[3] == 0 && to_string(c, 3) == "abc");
// ```
// Sources: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:37:48], [@rluba/jai-postgres, module.jai:165], [@nulldonut/tm, modules/id/module.jai:20]
to_c_string :: (s: string) -> *u8 {
    result := cast(*u8) alloc(s.count + 1);

    assert(result != null);
    memcpy(result, s.data, s.count);
    result[s.count] = 0;

    return result;
}

// Sets the value `memory` points to back to the default for its type.
//
// ```jai
// Point :: struct {
//     x := 5;
//     y := 6;
// }
// p: Point;
// p.x = 100;
// Initialize(*p);
// assert(p.x == 5 && p.y == 6);
// ```
// Sources: [@davidcolson/ui, ui.jai:419], [@toolateralus/tali, modules/Arena.jai:36], [@demonkingswarn/ldtkloader.jai, module.jai:56]
Initialize :: (memory: *$T) {
    memory.* = T.{};
}

#scope_module
// `check_element_alignment` for a type of any alignment.
check_type_alignment :: (memory: *$T) #expand {
    check_element_alignment(memory);
    #if align_of(T) <= 16 assert_text(cast(u64) memory % align_of(T) == 0, "the allocator returned storage that is not aligned as far as its type needs");
}

// Sets `count` consecutive elements to their defaults. Numbers, booleans and pointers default to all
// zero bytes, so those are cleared in one `memset` instead of one `Initialize` call per element.
initialize_elements :: (memory: *$T, count: s64) {
    #if size_of(T) == 0 {
        return;
    } else #if is_zero_default(T) {
        memset(memory, 0, count * size_of(T));
    } else {
        for index: 0..count - 1 Initialize(memory + index);
    }
}

is_zero_default :: ($T: Type) -> bool {
    tag := (cast(*Type_Info) T).type;
    return tag == .INTEGER || tag == .FLOAT || tag == .BOOL || tag == .POINTER;
}
#scope_export

// Allocates a `T` with `context.allocator` and returns a pointer to it. The value starts as the default for `T`.
// Free it with `free`.
//
// ```jai
// Point :: struct {
//     x := 1;
//     y := 2;
// }
// p := New(Point);
// defer free(p);
// assert(p.x == 1 && p.y == 2);
// ```
//
// - initialize: set to `false` to skip setting the default; the bytes are then whatever the allocator returned.
// - initialized: deprecated, use `initialize`. It is the last parameter, so positional calls never reach it.
// Sources: [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:21:33], [@demonkingswarn/dix, module.jai:60], [@dinkelspiel/lavender, src/compositor/layout.jai:67]
New :: ($T: Type, $initialize := true, $initialized := true #deprecated "use initialize") -> *T {
    memory := cast(*T) alloc(size_of(T));

    assert(memory != null);
    check_type_alignment(memory);
    #if initialize && initialized Initialize(memory);

    return memory;
}

// Allocates `count` elements of `T` with `allocator`, the context allocator by default. They start as the default for `T`.
//
// The second result is the pointer the allocator gave out. Free that one, not `result.data`, which may have been moved
// forward to meet `alignment`.
//
// ```jai
// numbers, base := NewArray(4, int);
// defer free(base);
// numbers[3] = 9;
// assert(numbers.count == 4 && numbers[0] == 0);
// ```
//
// - alignment: in bytes, a power of two. The type's own alignment when negative.
// - initialize: set to `false` to leave the elements as the allocator returned them.
// - allocator: where the elements come from. Free the base with that allocator.
// - initialized: deprecated, use `initialize`. It is the last parameter, so positional calls never reach it.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:34:05], [@mimhufford/adventofcode, 2015/06.jai:4], [@rluba/jai-postgres, module.jai:75]
NewArray :: (count: s64, $T: Type, $initialize := true, alignment: s32 = -1, allocator := context.allocator, $initialized := true #deprecated "use initialize") -> (result: [] T, unaligned_base: *void) {
    assert(count >= 0);
    desired := cast(s64) alignment;
    if desired < 0 desired = align_of(T);

    assert(desired >= align_of(T) && (desired & (desired - 1)) == 0);
    if count == 0 return .{}, null;

    #if size_of(T) > 0 assert(count <= (0x7fffffffffffffff - desired) / size_of(T));
    base := alloc(count * size_of(T) + desired - 1, allocator);

    assert(base != null);
    data := cast(*T) align_forward(cast(s64) base, desired);
    result: [] T = .{ count, data };

    #if initialize && initialized initialize_elements(result.data, count);

    return result, base;
}

// Rounds `orig_size` up to a multiple of `alignment`.
//
// ```jai
// assert(align_forward(13, 8) == 16);
// assert(align_forward(16, 8) == 16);
// ```
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:34:05], [@tracemyers/ack, allocation/linear_allocator.jai:175], [@tackwin/iceescape, src/WRender.jai:2478]
align_forward :: inline (orig_size: s64, alignment: s64) -> s64 {
    assert(alignment > 0);
    return ((orig_size + alignment - 1) / alignment) * alignment;
}

// Makes `allocator` the `context.allocator` until the end of the enclosing scope, then puts the old one back.
//
// Only this restores it. A plain `context.allocator = x` is not undone at the end of a block: it stays set after the
// block, until something sets it again. Use `push_allocator`, or keep the old value and put it back yourself, whenever
// the change should end with the scope.
//
// ```jai
// {
//     push_allocator(temp);
//     text := sprint("%", 123); // lives in temporary storage
//     assert(text == "123");
// }
// reset_temporary_storage();
//
// before := context.allocator;
// {
//     context.allocator = temp; // not undone when the block ends
// }
// assert(context.allocator.proc == temp.proc);
// context.allocator = before;
// ```
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:39:30], [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:25], [@jblow-stream-2023-06-09-compilerrrrrr, 0:42:44]
push_allocator :: (allocator: Allocator) #expand #no_debug {
    previous_allocator := context.allocator;
    context.allocator = allocator;
    `defer context.allocator = previous_allocator;
}

// Makes `Allocator.{proc, data}` the `context.allocator` until the end of the enclosing scope. As with the other form,
// a plain `context.allocator = x` is not undone at the end of a block.
//
// - proc: the allocator procedure.
// - data: handed to `proc` on every call.
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:39:30], [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:25], [@jblow-stream-2023-06-09-compilerrrrrr, 0:42:44]
push_allocator :: (proc: Allocator_Proc, data: *void) #expand #no_debug {
    previous_allocator := context.allocator;
    context.allocator = Allocator.{ proc, data };
    `defer context.allocator = previous_allocator;
}

#scope_module

#import "internal/allocation/element-alignment";
