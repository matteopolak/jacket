// Checks the rules of docs/spec/memory/allocators.md.
#import "Basic";
#import "Pool";

Tally :: struct {
    allocations: int;
    frees: int;
    bytes: s64;
}

// An allocator is one procedure and one data pointer; this one counts and forwards.
counting_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    tally := cast(*Tally) data;

    if mode == .ALLOCATE || mode == .RESIZE {
        tally.allocations += 1;
        tally.bytes += size;
    } else if mode == .FREE {
        tally.frees += 1;
    }

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

Counted :: struct {
    a, b: int;
}

make_temporary_bytes :: () -> *u8 {
    return cast(*u8) talloc(16);
}

main :: () {
    // Allocator model: an allocator is a procedure pointer plus data, so the caller picks it.
    tally: Tally;
    counting := Allocator.{ counting_proc, *tally };

    assert(type_of(counting.proc) == type_of(counting_proc) && counting.data == *tally);

    {
        push_context {
            context.allocator = counting;
            // Allocation and initialisation are separate: `alloc` hands out memory without running initialisers.
            raw := alloc(24);

            assert(raw != null);
            free(raw);
            // `New` allocates through the context allocator and initialises.
            c := New(Counted);

            assert(c.a == 0 && c.b == 0);
            free(c);
            // The caller's choice decides where a string and a dynamic array allocate.
            s := copy_string("spec");

            assert(s == "spec");
            free(s);
            arr: [..] int;

            array_add(*arr, 1);
            array_add(*arr, 2);
            array_free(arr);
        }
    }

    assert(tally.allocations >= 4 && tally.frees == 4);
    assert(tally.bytes >= 24 + size_of(Counted));

    // After the context is restored the counting allocator is no longer asked.
    before := tally.allocations;
    discard := alloc(8);

    free(discard);
    assert(tally.allocations == before);

    // Allocator lifetime: a second allocator can be pushed over the first and ends when its scope does.
    other: Tally;

    {
        push_context {
            context.allocator = counting;

            {
                push_context {
                    context.allocator = Allocator.{ counting_proc, *other };
                    p := alloc(8);
                    free(p);
                }
            }

            q := alloc(8);

            free(q);
        }
    }

    assert(other.allocations == 1 && tally.allocations == before + 1);

    // Heaps and pools: a pool takes blocks from the default allocator and portions them out; reset releases all of them.
    pool: Pool;

    set_allocators(*pool);
    one := get(*pool, 100);
    two := get(*pool, 100);

    assert(one != null && two != null && one != two);
    reset(*pool);
    assert(get(*pool, 100) == one);

    {
        push_context {
            context.allocator = Allocator.{ pool_allocator_proc, *pool };
            via_context := alloc(32);
            assert(via_context != null);
        }
    }

    release(*pool);

    // Temporary storage: allocations advance a cursor and `reset_temporary_storage` returns to the start.
    reset_temporary_storage();
    first := cast(*u8) talloc(64);
    second := cast(*u8) talloc(64);

    assert(second >= first + 64);
    reset_temporary_storage();
    again := cast(*u8) talloc(64);

    assert(again == first);

    // Lifetime: a temporary block may be returned from the procedure that made it.
    block := make_temporary_bytes();
    block[0] = 7;
    block[15] = 9;
    assert(block[0] == 7 && block[15] == 9);

    // A saved mark with the matching set works like a secondary stack.
    reset_temporary_storage();
    mark := get_temporary_storage_mark();
    scratch := cast(*u8) talloc(128);

    set_temporary_storage_mark(mark);
    reused := cast(*u8) talloc(128);

    assert(reused == scratch);

    // A dynamic array on the temporary allocator needs no explicit free.
    reset_temporary_storage();

    {
        push_context {
            context.allocator = temp;
            numbers: [..] int;
            for 0..99 array_add(*numbers, it);
            assert(numbers.count == 100 && numbers[99] == 99);
        }
    }

    reset_temporary_storage();

    // Overflow: allocations larger than the first page fall to overflow pages and stay valid.
    huge := cast(*u8) talloc(64 * 1024 * 1024);
    huge[0] = 1;
    huge[64 * 1024 * 1024 - 1] = 2;
    assert(huge[0] == 1 && huge[64 * 1024 * 1024 - 1] == 2);
    reset_temporary_storage();

    // Threads and context: the temporary storage is reached through the context pointer, and a context
    // without temporary storage makes the temporary allocator fall back to the default allocator.
    {
        push_context {
            context.temporary_storage = null;
            fallback := cast(*u8) talloc(32);

            assert(fallback != null);
            fallback[31] = 5;
            assert(fallback[31] == 5);
        }
    }

    assert(context.temporary_storage != null);

    // Compile-time allocation: allocations made while compiling live for the compile and are not carried to run time.
    COMPILE_TIME_SUM :: #run () -> int {
        p := cast(*int) alloc(size_of(int) * 4);
        for 0..3 p[it] = it + 1;

        sum := p[0] + p[1] + p[2] + p[3];

        free(p);

        return sum;
    } ();

    assert(COMPILE_TIME_SUM == 10);
}
