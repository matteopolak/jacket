// The layout of `context.temporary_storage` as Basic uses it: the first page is the storage the
// context starts with, and requests that do not fit go to overflow pages taken from
// `overflow_allocator` (the context allocator by default). Resetting frees the overflow pages and
// keeps the first page.
// Sources: [@gufnz/jaimodules-jai_parser, examples/differential_test.jai:636], [@feather-io/falcon, server.jai:276], [@petengine/petengine, source/common/debug.jai:671]
Temporary_Storage_Paged_Alloc :: struct {
    #as using base: Temporary_Storage;
    #overlay (implementation_data) using derived: struct {
        overflow_allocator: Allocator;
        overflow_pages: *Overflow_Page;
        original_data: *u8;
        original_size: s64;
        current_page_bytes_occupied: s64;
    }
}

// A position in temporary storage, from [get_temporary_storage_mark]. Pass it to
// [set_temporary_storage_mark] to free what was allocated after it.
// Sources: [@chowdhury-dsp/wdf_compiler, compiler/modules/scratch.jai:13], [@ostef/modules, Common/memory.jai:126], [@dmitrii-konarev/vk-engine, Modules/Common/memory.jai:126]
Temporary_Storage_State :: struct {
    top_overflow_page: *Overflow_Page;
    current_page_bytes_occupied: s64;
    total_bytes_occupied: s64;
}

// The header of an overflow page of temporary storage. The page's bytes follow it, after the header
// rounded up to a multiple of 32 bytes.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:01:26], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:59], [@jblow-2020-12-06-q-programming-language-users, 0:29:43]
Overflow_Page :: struct {
    next: *Overflow_Page;
    allocator: Allocator;
    size: s64;
}

// The byte freed temporary storage is filled with by [set_temporary_storage_mark] when Basic's
// `TEMP_ALLOCATOR_OVERWRITE_MEMORY` or `TEMP_ALLOCATOR_POISON_FREED_MEMORY` parameter is on, so a stale pointer reads garbage.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:31:26], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:47:15], [@jblow-stream-2023-09-12-super-morning-o-bros, 0:04:48]
SET_STORAGE_MARK_STAMP :: 0xda;
// The temporary allocator: a scratch heap that is never freed piece by piece. Everything in it goes away together when
// `reset_temporary_storage` runs, which a program typically does once per frame or request. Use it for short-lived results
// so there is nothing to track or free. Set `context.allocator = temp` or use `push_allocator(temp)` to send allocations
// there.
//
// ```jai
// text := tprint("%, %", 1, 2); // allocated in temporary storage
// assert(text == "1, 2");
// reset_temporary_storage();
// ```
// Sources: [@jblow-stream-2022-07-11-bananas-resurrection, 0:51:35], [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:43:07], [@dinkelspiel/lavender, src/common/ini.jai:6]
temp :: Allocator.{ temporary_allocator_proc, null };
// Another name for [temp].
// Sources: [@jblow-stream-2022-01-28-getrect, 0:49:37], [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 1:41:54], [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:13:31]
temporary_allocator :: temp;

// The older name of [temp].
// Sources: [@davidcolson/photon, modules/uniform/parse.jai:264], [@rluba/jai-date, example.jai:8]
__temporary_allocator :: temp #deprecated;

// Allocates `size` bytes in temporary storage. They are not cleared, must not be freed, and last until the temporary
// storage is reset.
//
// ```jai
// bytes := cast(*u8) talloc(32);
// bytes[0] = 1;
// reset_temporary_storage();
// ```
// Sources: [@ninadsachania/elementary-cellular-automaton, modules/raylib/extra.jai:13], [@ninadsachania/snowflake-recursion, modules/raylib/extra.jai:13], [@wz-wahffle/n64, modules/Raylib/extra.jai:13]
talloc :: inline (size: s64) -> *void {
    return temporary_allocator_proc(.ALLOCATE, size, 0, null, null);
}

// Another name for [talloc].
// Sources: [@jblow-stream-2021-05-04-editing-text-files-3, 2:01:14], [@gufnz/jaimodules-jai_parser, examples/differential_runner.jai:1139], [@apilatosba/vulkan_jai, vulkan.jai:3166]
temporary_alloc :: inline (size: s64) -> *void {
    return talloc(size);
}

// A string of `count` bytes in temporary storage. It must not be freed; it lasts until the temporary storage is reset.
// The bytes are not cleared.
//
// ```jai
// s := talloc_string(3);
// memcpy(s.data, "abc".data, 3);
// assert(s == "abc");
// reset_temporary_storage();
// ```
// Sources: [@ivo-balbaert/the_way_to_jai, examples/21/21.1_temp_storage.jai:19], [@rluba/jai-csv, module.jai:131], [@smari/jai-crypto, sha.jai:111]
talloc_string :: (count: int) -> string {
    data := cast(*u8) talloc(count);
    assert(data != null || count == 0);
    return .{ count, data };
}

// A copy of `s` in temporary storage. It must not be freed; it lasts until the temporary storage is
// reset.
//
// ```jai
// copy := copy_temporary_string("scratch");
// assert(copy == "scratch");
// reset_temporary_storage();
// ```
// Sources: [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:15:38], [@jai-toolbox/text, module.jai:37], [@arjenwitteveen/jai-midi, platforms/linux.jai:469]
copy_temporary_string :: inline (s: string) -> string {
    result := talloc_string(s.count);
    memcpy(result.data, s.data, s.count);
    return result;
}

// A copy of `s` in temporary storage followed by a zero byte, for passing to C. It must not be freed; it lasts until the
// temporary storage is reset.
//
// ```jai
// c := temp_c_string("hi");
// assert(c[0] == #char "h" && c[2] == 0);
// reset_temporary_storage();
// ```
// Sources: [@corruptmemory/jai-wayland, first.jai:398], [@gmoshkin/dotfiles, jai/aliases.jai:95], [@arnaudvalensi/squirrel-whisperer, src/config.jai:53]
temp_c_string :: (s: string) -> *u8 {
    result := cast(*u8) talloc(s.count + 1);

    assert(result != null);
    memcpy(result, s.data, s.count);
    result[s.count] = 0;

    return result;
}

// The allocator procedure behind [temp]. It allocates from `context.temporary_storage`, ignores
// `.FREE`, and grows the newest allocation in place on `.RESIZE` when there is room. With no
// temporary storage in the context it passes the request to the context allocator.
//
// ```jai
// bytes := cast(*u8) temporary_allocator_proc(.ALLOCATE, 16, 0, null, null);
// assert(bytes != null);
// reset_temporary_storage();
// ```
// Sources: [@jblow-stream-2022-07-11-bananas-resurrection, 0:51:35], [@gmoshkin/dotfiles, jai/stuff.jai:218], [@chowdhury-dsp/wdf_compiler, compiler/modules/scratch.jai:52]
temporary_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "Basic temporary storage";
        }

        return cast(*void) cast(u64) Allocator_Caps.HINT_I_AM_PER_FRAME_TEMPORARY_STORAGE;
    }

    if mode == .FREE return null;

    if mode != .ALLOCATE && mode != .RESIZE {
        assert_text(mode == .STARTUP || mode == .SHUTDOWN || mode == .THREAD_START || mode == .THREAD_STOP, "unsupported temporary allocator mode");
        return null;
    }

    assert(requested_size >= 0 && old_size >= 0);
    ts := cast(*Temporary_Storage_Paged_Alloc) context.temporary_storage;
    if !ts {
        allocator := context.allocator;
        if allocator.proc == temporary_allocator_proc allocator = context.default_allocator;
        return allocator_call(allocator, mode, requested_size, old_size, old_memory);
    }

    alignment: s64 = TEMPORARY_ALIGNMENT;

    // Leaves room for rounding up to the alignment and for an overflow page's header.
    if requested_size > 0x7fffffffffffffff - 64 return null;
    if mode == .RESIZE && old_memory && requested_size <= align_forward(old_size, alignment) && cast(u64) old_memory % cast(u64) alignment == 0 return old_memory;

    if !ts.original_data && !ts.overflow_pages {
        ts.original_data = ts.data;
        ts.original_size = ts.size;
    }

    occupied := align_forward(cast(s64) ts.data + ts.current_page_bytes_occupied, alignment) - cast(s64) ts.data;
    padded := align_forward(requested_size, alignment);

    // The newest allocation on the current page grows where it is.
    if mode == .RESIZE && old_memory && cast(*u8) old_memory >= ts.data && cast(*u8) old_memory + align_forward(old_size, alignment) == ts.data + ts.current_page_bytes_occupied {
        start := cast(*u8) old_memory - ts.data;
        if padded <= ts.size - start {
            ts.total_bytes_occupied += start + padded - ts.current_page_bytes_occupied;
            ts.current_page_bytes_occupied = start + padded;
            ts.high_water_mark = max(ts.high_water_mark, ts.total_bytes_occupied);
            return old_memory;
        }
    }

    if padded > ts.size - occupied {
        if !add_new_page(ts, max(padded + alignment - 1, cast(s64) 4096)) return null;
        occupied = align_forward(cast(s64) ts.data, alignment) - cast(s64) ts.data;
    }

    result := ts.data + occupied;

    ts.total_bytes_occupied += occupied + padded - ts.current_page_bytes_occupied;
    ts.current_page_bytes_occupied = occupied + padded;
    ts.high_water_mark = max(ts.high_water_mark, ts.total_bytes_occupied);
    if mode == .RESIZE && old_memory memcpy(result, old_memory, min(old_size, requested_size));

    return result;
}

#scope_module
// The bytes to allocate for an overflow page that holds `data_size` bytes.
get_size_including_overflow_page_header :: (data_size: s64) -> s64 {
    return align_forward(size_of(Overflow_Page), 32) + data_size;
}

// Adds an overflow page of at least `minimum_size` bytes to `ts` and makes it current. Returns
// `false` when the overflow allocator fails.
add_new_page :: (ts: *Temporary_Storage_Paged_Alloc, minimum_size: s64) -> bool {
    allocator := ts.overflow_allocator;
    if !allocator.proc || allocator.proc == temporary_allocator_proc {
        allocator = context.allocator;
        if allocator.proc == temporary_allocator_proc allocator = context.default_allocator;
        ts.overflow_allocator = allocator;
    }

    page := cast(*Overflow_Page) allocator_call(allocator, .ALLOCATE, get_size_including_overflow_page_header(minimum_size), 0, null);
    if !page return false;

    page.next = ts.overflow_pages;
    page.allocator = allocator;
    page.size = minimum_size;
    ts.overflow_pages = page;
    ts.data = cast(*u8) page + align_forward(size_of(Overflow_Page), 32);
    ts.size = minimum_size;
    ts.current_page_bytes_occupied = 0;

    return true;
}

// Frees the overflow pages of `ts` newer than `page`, or all of them when `page` is null, and makes
// `page` (or the first page) current again.
free_pages_down_to :: (ts: *Temporary_Storage_Paged_Alloc, page: *Overflow_Page) {
    if !ts.original_data && !ts.overflow_pages {
        ts.original_data = ts.data;
        ts.original_size = ts.size;
    }

    while ts.overflow_pages != page {
        top := ts.overflow_pages;

        assert_text(top != null, "invalid temporary storage mark");
        ts.overflow_pages = top.next;
        allocator := top.allocator;

        #if FILL_FREED_STORAGE memset(cast(*u8) top + align_forward(size_of(Overflow_Page), 32), Fill.OVERFLOW_FREE_FILL_BYTE, top.size);
        allocator_call(allocator, .FREE, 0, get_size_including_overflow_page_header(top.size), top);
    }

    if page {
        ts.data = cast(*u8) page + align_forward(size_of(Overflow_Page), 32);
        ts.size = page.size;
    } else {
        ts.data = ts.original_data;
        ts.size = ts.original_size;
    }
}
#scope_export

// The current position in temporary storage. Pass it to `set_temporary_storage_mark` to free everything allocated after
// this point while keeping what came before.
// Sources: [@gufnz/jaimodules-jai_parser, examples/snapshot_oracle.jai:154], [@tracemyers/ack, json.jai:1383], [@sjorsdonkers/toml-jai, src/deserialize.jai:276]
get_temporary_storage_mark :: inline () -> Temporary_Storage_State {
    ts := cast(*Temporary_Storage_Paged_Alloc) context.temporary_storage;
    if !ts return .{};
    return .{ ts.overflow_pages, ts.current_page_bytes_occupied, ts.total_bytes_occupied };
} @TemporaryStorageMark

// Rewinds temporary storage to `state`, a value from `get_temporary_storage_mark`. Everything allocated since then is gone.
//
// ```jai
// mark := get_temporary_storage_mark();
// scratch := tprint("%", 12345);
// assert(scratch == "12345");
// set_temporary_storage_mark(mark);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, examples/snapshot_oracle.jai:155], [@tracemyers/ack, json.jai:1384], [@sjorsdonkers/toml-jai, src/deserialize.jai:277]
set_temporary_storage_mark :: inline (state: Temporary_Storage_State, loc := #caller_location) {
    ts := cast(*Temporary_Storage_Paged_Alloc) context.temporary_storage;
    if !ts return;

    #if FILL_FREED_STORAGE {
        assert(state.current_page_bytes_occupied >= 0);
        end := ifx ts.overflow_pages == state.top_overflow_page then ts.current_page_bytes_occupied else -1;

        free_pages_down_to(ts, state.top_overflow_page);
        if end < 0 end = ts.size;

        assert(state.current_page_bytes_occupied <= end && end <= ts.size);
        memset(ts.data + state.current_page_bytes_occupied, SET_STORAGE_MARK_STAMP, end - state.current_page_bytes_occupied);
    } else {
        free_pages_down_to(ts, state.top_overflow_page);
    }

    ts.current_page_bytes_occupied = state.current_page_bytes_occupied;
    ts.total_bytes_occupied = state.total_bytes_occupied;
    ts.last_set_mark_location = loc;
} @RestoresTemporaryStorage

// Rewinds temporary storage to where it is now when the enclosing scope ends. Put it at the top of a procedure that makes
// temporary strings so its callers don't pile them up.
//
// ```jai
// shout :: (s: string) -> int {
//     auto_release_temp();
//     upper := tprint("%!", s);
//     return upper.count;
// }
// assert(shout("hey") == 4);
// ```
// Sources: [@mimhufford/adventofcode, 2015/04.jai:15], [@konnortimmons1297/code_searcher, code_search.jai:45], [@fda0/mati-engine, tests.jai:3]
auto_release_temp :: (loc := #caller_location) #expand {
    mark := get_temporary_storage_mark();
    `defer set_temporary_storage_mark(mark, loc);
}

// Points the temporary storage `ts` at `size` bytes of memory at `data` and empties it. A program that does not start
// through the standard runtime (a plugin, a kernel, a wasm module) calls it before it allocates, then sets
// `context.temporary_storage` to `ts`. Allocations past `size` go to overflow pages from `context.allocator`.
//
// ```jai
// memory: [1024] u8;
// storage: Temporary_Storage;
// set_initial_data(*storage, memory.count, memory.data);
// push_context {
//     context.temporary_storage = *storage;
//     assert(tprint("%", 5) == "5");
// }
// ```
// Sources: [@chowdhury-dsp/wdf_compiler, compiler/modules/wdf_compile.jai:67], [@dlandahl/theos-2, kernel/kernel.jai:265], [@yanchith/prototype, src/wasm_lib.jai:118]
set_initial_data :: (ts: *Temporary_Storage, size: s64, data: *void) #no_context {
    paged := cast(*Temporary_Storage_Paged_Alloc) ts;

    paged.* = .{};
    paged.data = data;
    paged.size = size;
    paged.original_data = data;
    paged.original_size = size;
}

// Frees everything in the temporary storage `_ts`: its overflow pages are released and its first
// page is empty again. A null `_ts` does nothing. [reset_temporary_storage] with no argument does
// this to `context.temporary_storage`.
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja, 5:11:37], [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:54:16], [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:04:53]
reset_temporary_storage :: (_ts: *Temporary_Storage) {
    if !_ts return;

    ts := cast(*Temporary_Storage_Paged_Alloc) _ts;

    #if FILL_FREED_STORAGE {
        end := ifx ts.overflow_pages == null then ts.current_page_bytes_occupied else -1;
        free_pages_down_to(ts, null);
        if end < 0 end = ts.size;
        memset(ts.data, Fill.RESET_FILL_BYTE, end);
    } else {
        free_pages_down_to(ts, null);
    }

    ts.current_page_bytes_occupied = 0;
    ts.total_bytes_occupied = 0;
}

// Frees everything in temporary storage at once. Any pointer or string taken from it is invalid
// afterwards. To free only part of it, use [get_temporary_storage_mark] and [set_temporary_storage_mark].
//
// ```jai
// a := tprint("one");
// b := tprint("two");
// assert(a == "one" && b == "two");
// reset_temporary_storage();
// ```
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja, 5:11:37], [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:54:16], [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:04:53]
reset_temporary_storage :: () {
    reset_temporary_storage(context.temporary_storage);
} @ResetsTemporaryStorage

#scope_file
Fill :: #import "internal/temporary-fill";

// Whether storage that is given up is overwritten, as either parameter asks.
FILL_FREED_STORAGE :: TEMP_ALLOCATOR_OVERWRITE_MEMORY || TEMP_ALLOCATOR_POISON_FREED_MEMORY;

TEMPORARY_ALIGNMENT :: 16;
