// Ours: memory too small for one item leaves a pool uninitialized, so it can be given more.
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    small: [4] u8;
    big: [4096] u8;

    objects: Object_Pool(s64);

    assert(init_in_memory(*objects, small.data, small.count) == 0);
    assert(init_in_memory(*objects, big.data, big.count) > 0);

    handles: Handle_Pool(s64);

    handles.generation_limit = 3;
    assert(init_in_memory(*handles, small.data, small.count) == 0);
    assert(init_in_memory(*handles, big.data, big.count) > 0);
    assert(handles.generation_limit == 3);
    print("ok\n");
}

//= stdout
//| ok
