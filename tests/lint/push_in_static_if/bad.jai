#import "Basic";

USE_ARENA :: true;
USE_POOL :: false;
MODE :: 1;

main :: () {
    arena := context.allocator;

    #if USE_ARENA {
        push_allocator(arena);
    }

    #if USE_POOL {
        print("pool\n");
    } else {
        push_allocator(arena);
    }

    #if USE_ARENA push_allocator(arena.proc, arena.data);

    #if MODE == {
        case 1;
            push_allocator(arena);
        case;
            push_allocator(arena);
    }

    print("%\n", USE_ARENA);
}
