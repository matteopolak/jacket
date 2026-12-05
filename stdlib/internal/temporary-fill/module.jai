// The bytes Basic's paged temporary storage writes over memory it gives up while
// `TEMP_ALLOCATOR_OVERWRITE_MEMORY` is on, so a stale pointer reads recognizable garbage.

// What `reset_temporary_storage` fills the first page with.
RESET_FILL_BYTE :: 0xdb;

// What an overflow page is filled with before it is freed.
OVERFLOW_FREE_FILL_BYTE :: 0xdc;
