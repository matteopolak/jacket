// Ours: Windows' own unwinder walks frames of every size, so a trace through them reaches `main`.

#import "Basic";

kernel32 :: #system_library "kernel32";

RtlCaptureStackBackTrace :: (skip: u32, count: u32, frames: **void, hash: *u32) -> u16 #foreign kernel32;
RtlLookupFunctionEntry :: (pc: u64, image_base: *u64, history: *void) -> *u32 #foreign kernel32;

// The start of the procedure that holds `pc`, from the image's unwind table.
procedure_at :: (pc: *void) -> u64 {
    base: u64;
    entry := RtlLookupFunctionEntry(cast(u64) pc, *base, null);
    if !entry return 0;
    return base + entry.*;
}

// No frame of its own size: the allocation is zero.
small :: () -> int {
    frames: [32] *void;
    count := RtlCaptureStackBackTrace(0, frames.count, frames.data, null);

    wanted := u64.[cast(u64) cast(*void) small, cast(u64) cast(*void) large, cast(u64) cast(*void) main];
    found := 0;

    for 0..cast(int) count - 1 {
        if found < wanted.count && procedure_at(frames[it]) == wanted[found] found += 1;
    }

    return found;
}

// Past one page, so the stack is probed after it is taken.
large :: () -> int {
    buffer: [20000] u8;
    buffer[19999] = 1;
    found := small();
    return found + buffer[19999] - 1;
}

main :: () {
    found := large();
    if found != 3 {
        print("the unwinder found % of 3 procedures\n", found);
        exit(1);
    }
}
