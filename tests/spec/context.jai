// Checks the rules of docs/spec/memory/context.md.
#import "Basic";

#add_context depth: int = 7;
#add_context tag: string = "base";
#add_context value := 42;

Test_Report :: struct {
    failures: int;
    last: string;
}

#add_context epic_fail: Test_Report;

Count :: struct {
    allocations: int;
}

count_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode == .ALLOCATE || mode == .RESIZE {
        (cast(*Count) data).allocations += 1;
    }

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

// A callee leaves information in the context for its caller.
record_failure :: (text: string) {
    context.epic_fail.failures += 1;
    context.epic_fail.last = text;
}

// Library-style code that never anticipated allocator substitution still allocates through the context.
library_call :: () -> string {
    return sprint("%-%", 1, 2);
}

default_allocator_proc :: (chosen := context.allocator) -> Allocator_Proc {
    return chosen.proc;
}

read_depth :: () -> int {
    return context.depth;
}

bump :: () {
    context.depth += 1;
}

depth_in_push :: (target: int) -> int {
    ctx := context;
    ctx.depth = target;
    push_context ctx {
        return read_depth();
    }

    return -1;
}

c_side :: () -> int #c_call {
    fresh: #Context;
    push_context fresh {
        return context.depth;
    }
}

main :: () {
    // ctx.1: the context carries allocator, logger, temporary storage, thread index and added fields.
    assert(context.allocator.proc != null, "allocator");
    assert(context.logger != null, "logger");
    assert(context.temporary_storage != null, "temporary storage");
    #assert type_of(context.thread_index) == u32;
    assert(context.tag == "base", "added field");

    // ctx.3: #add_context adds a field with its default.
    assert(context.depth == 7, "default of an added field");

    // ctx.2, ctx.4: push_context installs a modified copy for its block only.
    {
        ctx := context;
        ctx.depth = 99;
        push_context ctx {
            assert(read_depth() == 99, "callee sees the pushed copy");
        }

        assert(ctx.depth == 99, "the copy itself is unchanged");
        assert(read_depth() == 7, "restored after the block");
    }

    // ctx.5: assignments write through the active context, so callees see them.
    bump();
    assert(context.depth == 8, "callee's write is visible");
    context.depth += 1;
    assert(read_depth() == 9, "caller's write is visible to callees");
    context.depth = 7;

    // ctx.6: push_context restores on return, break and continue.
    assert(depth_in_push(50) == 50, "return from inside push_context");
    assert(context.depth == 7, "restored after return");

    for 1..3 {
        ctx := context;
        ctx.depth = 100 + it;
        push_context ctx {
            if it == 1 continue;
            if it == 2 break;
        }
    }

    assert(context.depth == 7, "restored after continue and break");

    // ctx.7: push_context,defer_pop keeps the context until the end of the enclosing block.
    {
        ctx := context;
        ctx.depth = 31;
        push_context,defer_pop ctx;
        assert(read_depth() == 31, "held for the rest of the block");
    }

    assert(read_depth() == 7, "popped at the end of the block");

    // ctx.8: a context value is copied when pushed; a pointer to one is used as it is.
    {
        ctx := context;
        ctx.depth = 20;
        push_context ctx {
            context.depth = 21;
        }

        assert(ctx.depth == 20, "the block changed its own copy");

        push_context *ctx {
            context.depth = 22;
        }

        assert(ctx.depth == 22, "the block changed the context pointed to");

        {
            push_context,defer_pop ctx;
            context.depth = 23;
        }

        assert(ctx.depth == 22, "defer_pop copies too");
    }

    // A literal with no type written is a context, its other members at their defaults.
    push_context .{ depth = 333 } {
        assert(context.depth == 333 && context.tag == "base" && context.allocator.proc != null);
    }

    {
        push_context,defer_pop .{ depth = 334 };
        assert(read_depth() == 334);
    }

    // ctx.10: a #c_call body can establish a context with push_context.
    assert(c_side() == 7, "#Context defaults inside #c_call");

    // ctx.13: indirect calls pass the active context too.
    reader := read_depth;

    {
        ctx := context;
        ctx.depth = 64;
        push_context ctx {
            assert(reader() == 64, "indirect call sees the pushed context");
        }
    }

    // The context members: the base members come first and a program's own members follow.
    assert(context.value == 42 && context.epic_fail.failures == 0);
    record_failure("boom");
    assert(context.epic_fail.failures == 1 && context.epic_fail.last == "boom");
    context.epic_fail = .{};

    // The context is passed by reference: a change by a callee outlives the call.
    before_pointer := *context;

    bump();
    assert(*context == before_pointer && context.depth == 8);
    context.depth = 7;

    // Allocators: default allocation goes through `context.allocator`, in library code too.
    counted: Count;

    {
        copy := context;
        copy.allocator = Allocator.{ count_proc, *counted };
        push_context copy {
            text := library_call();

            assert(text == "1-2");
            numbers: [..] int;

            array_add(*numbers, 1);
            array_free(numbers);
            free(text);
            fresh := New(int);

            free(fresh);
            assert(context.allocator.proc == count_proc);
        }
    }

    assert(counted.allocations >= 3 && context.allocator.proc != count_proc);

    // Substituting the temporary allocator sends allocations to temporary storage.
    {
        copy := context;
        copy.allocator = temp;
        push_context copy {
            scratch := library_call();
            assert(scratch == "1-2");
        }
    }

    reset_temporary_storage();

    // A context without temporary storage still serves `talloc`, from the default allocator.
    {
        copy := context;
        copy.temporary_storage = null;
        push_context copy {
            bytes := cast(*u8) talloc(8);
            assert(bytes != null);
        }
    }

    // The context begins with the members of `Context_Base`: the same bytes read through either type.
    base_view := cast(*Context_Base) *context;

    assert(base_view.thread_index == context.thread_index);
    assert(base_view.allocator.proc == context.allocator.proc && base_view.logger == context.logger);
    #assert size_of(#Context) > size_of(Context_Base);

    // `context.allocator` is accepted as the default value of an argument.
    assert(default_allocator_proc() == context.allocator.proc);

    {
        copy := context;
        copy.allocator = temp;
        push_context copy {
            assert(default_allocator_proc() == temp.proc);
        }
    }

    // Two pushed contexts share one type and set of fields but hold different values.
    {
        first := context;
        first.depth = 1;
        second := context;
        second.depth = 2;

        push_context first {
            assert(read_depth() == 1);

            push_context second {
                assert(read_depth() == 2);
            }

            assert(read_depth() == 1);
        }
    }

}
