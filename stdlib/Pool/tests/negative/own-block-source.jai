// test: should_fail("cannot take its blocks from itself")
// A pool made the context allocator before `set_allocators` would take its blocks from itself.
#import "Basic";
#import "Pool";

main :: () {
    pool: Pool;
    context.allocator = .{ pool_allocator_proc, *pool };
    New(int);
}

//= stdout
//= stderr
//= exit 1
