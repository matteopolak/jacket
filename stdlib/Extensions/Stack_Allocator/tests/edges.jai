// Boundaries of the stack allocator: exact fits, empty and negative sizes, the high-water mark,
// failed resizes, and the allocator procedure's modes.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Stack_Allocator";

exact_fit_and_one_byte_too_many :: () {
    storage: [256] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    // The header takes 24 bytes before an unaligned payload; find the largest size that fits.
    largest := 0;

    for size: 0..256 {
        reset(*stack);
        if allocate(*stack, size, 1) != null largest = size;
    }

    expect(largest > 200 && largest <= 256 - 24, tprint("largest block % leaves room for its header", largest));
    reset(*stack);
    block := cast(*u8) allocate(*stack, largest, 1);

    require(block != null);
    memset(block, 0xab, largest);
    expect(allocate(*stack, 1, 1) == null, "full");
    reset(*stack);
    expect(allocate(*stack, largest + 1, 1) == null, "one byte too many");
} @test

empty_and_negative_sizes :: () {
    storage: [256] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    expect(allocate(*stack, -1) == null, "negative size");
    expect_equal(statistics(*stack).blocks, 0);

    a := allocate(*stack, 0);
    b := allocate(*stack, 0);

    expect(a != null && b != null && a != b, "empty blocks are distinct");
    expect_equal(statistics(*stack).blocks, 2);
    expect(release(*stack, b) && release(*stack, a), "both pop");
    expect_equal(statistics(*stack).used, 0);
    expect(!release(*stack, null), "null is ignored");
    expect(resize(*stack, null, -5) == null, "resize of null to a negative size");

    block := allocate(*stack, 10);

    expect(resize(*stack, block, -1) == null, "negative resize fails");
    expect(resize(*stack, block, 0) == block, "resize to nothing keeps the block");
    expect(release(*stack, block), "still the newest");
} @test

high_water_remembers_the_peak :: () {
    storage: [1024] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    start := mark(*stack);

    allocate(*stack, 400);
    peak := statistics(*stack).used;

    expect_equal(statistics(*stack).high_water, peak);

    rewind(*stack, start);
    stats := statistics(*stack);

    expect(stats.used == 0 && stats.blocks == 0, "rewound");
    expect_equal(stats.high_water, peak);

    allocate(*stack, 100);
    expect_equal(statistics(*stack).high_water, peak);

    block := allocate(*stack, 10);

    resize(*stack, block, 600);
    expect(statistics(*stack).high_water > peak, "growing in place raises the mark");
    expect_equal(statistics(*stack).capacity, 1024);

    reset(*stack);
    expect(statistics(*stack).high_water > peak, "reset keeps the mark");
} @test

alignments_from_one_to_a_page :: () {
    storage: [16384] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    for alignment: s64.[1, 2, 4, 8, 16, 32, 64, 256, 1024, 4096] {
        allocate(*stack, 3, 1);
        block := allocate(*stack, 5, alignment);

        require(block != null, tprint("alignment %", alignment));
        expect((cast(u64) block & cast(u64) (alignment - 1)) == 0, tprint("block aligned to %", alignment));
        expect(owns(*stack, block), "owned");
    }
} @test

failed_resize_keeps_the_block :: () {
    storage: [512] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    older := cast(*u8) allocate(*stack, 40);
    newer := allocate(*stack, 40);

    for 0..39 older[it] = cast(u8) (it + 1);

    expect(resize(*stack, older, 100000) == null, "moving an old block with no room");
    for 0..39 expect_equal(older[it], cast(u8) (it + 1));

    expect(resize(*stack, newer, 100000) == null, "growing the newest with no room");
    expect_equal(statistics(*stack).blocks, 2);
    expect(release(*stack, newer), "newest still pops");
    expect(release(*stack, older), "and so does the older one");
    expect_equal(statistics(*stack).used, 0);
} @test

shrinking_the_newest_block_returns_space :: () {
    storage: [512] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    block := allocate(*stack, 200);
    big := statistics(*stack).used;

    resize(*stack, block, 50);
    expect(statistics(*stack).used == big - 150, "top follows the new size");
    next := cast(*u8) allocate(*stack, 10, 1);

    expect(next != null && next < cast(*u8) block + 200, "the freed tail is reused");
} @test

moved_block_frees_its_old_space_later :: () {
    storage: [1024] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    a := allocate(*stack, 100);
    b := allocate(*stack, 100);
    moved := resize(*stack, a, 200);

    require(moved != null);
    expect_equal(statistics(*stack).blocks, 3);

    expect(release(*stack, moved), "newest pops");
    expect(release(*stack, b), "b pops and takes the released a with it");
    expect_equal(statistics(*stack).blocks, 0);
    expect_equal(statistics(*stack).used, 0);
} @test

allocator_procedure_modes :: () {
    storage: [512] u8;
    stack: Stack_Allocator;

    init_in_memory(*stack, storage.data, storage.count);

    name: string;
    caps := cast(u64) stack_allocator_proc(.CAPS, 0, 0, *name, *stack);

    expect(caps & cast(u64) Allocator_Caps.FREE != 0, "reports FREE");
    expect(caps & cast(u64) Allocator_Caps.IS_THIS_YOURS != 0, "reports IS_THIS_YOURS");
    expect_equal(name, "Extensions/Stack_Allocator");

    block := stack_allocator_proc(.ALLOCATE, 16, 0, null, *stack);

    require(block != null);
    expect(stack_allocator_proc(.IS_THIS_YOURS, 0, 0, block, *stack) != null, "own block");
    outside: [16] u8;

    expect(stack_allocator_proc(.IS_THIS_YOURS, 0, 0, outside.data, *stack) == null, "foreign block");
    expect(stack_allocator_proc(.IS_THIS_YOURS, 0, 0, null, *stack) == null, "null is nobody's");

    grown := stack_allocator_proc(.RESIZE, 64, 16, block, *stack);

    expect(grown == block, "newest block grows in place");
    stack_allocator_proc(.FREE, 0, 0, block, *stack);
    expect_equal(statistics(*stack).used, 0);
} @test
