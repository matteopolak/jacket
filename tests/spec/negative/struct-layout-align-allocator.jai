// A dynamic array of a type aligned past what the allocator gives stops at the first growth.
#import "Basic";

Wide :: struct #align 64 {
    x: u8;
}

// Returns storage 16 bytes past a multiple of 64, as an allocator that promises 16 may.
crooked :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode != .ALLOCATE && mode != .RESIZE return null;

    memory := context.default_allocator.proc(.ALLOCATE, size + 80, 0, null, context.default_allocator.data);

    return cast(*u8) align_forward(cast(s64) memory, 64) + 16;
}

main :: () {
    values: [..] Wide;
    values.allocator = .{ crooked, null };
    array_add(*values);
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "the allocator returned storage for Wide that is not 64 byte aligned"
