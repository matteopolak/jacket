// The memory debugger's leak scan goes through every global the program describes, and `#modify`
// blocks leave none of theirs behind.
#import "Basic"()(MEMORY_DEBUGGER = true);

twice :: (x: $T) -> T #modify {
    if T == u8 then T = u16;

    return true;
} {
    return x + x;
}

Box :: struct(T: Type) #modify {
    if T == u8 then T = u16;

    return true;
} {
    value: T;
}

kept: *int;

main :: () {
    box: Box(u8);

    box.value = 300;
    kept = New(int);
    print("% % %\n", twice(cast(s32) 2), twice(1.5), box.value);
    report_memory_leaks();
}

// Ours: jaic's leak scan
//= stdout
//| 4 3 300
//| Memory leaks: 0 allocations / 0 bytes
//| Marked non-leaks: 1 allocations / 8 bytes
