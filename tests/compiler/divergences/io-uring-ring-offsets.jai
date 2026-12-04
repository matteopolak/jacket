// test: only(.LINUX)
// The offsets that map an io_uring's rings are constants: the submission ring is at 0, the completion ring at
// 0x8000000 and the entry array at 0x10000000. The special values `IORING_FILE_INDEX_ALLOC` and
// `IORING_REGISTER_FILES_SKIP` are all ones and -2.
#import "Basic";
#import "Linux";

main :: () {
    print("IORING_OFF_SQ_RING = %\n", IORING_OFF_SQ_RING);
    print("IORING_OFF_CQ_RING = %\n", IORING_OFF_CQ_RING);
    print("IORING_OFF_SQES = %\n", IORING_OFF_SQES);
    print("IORING_FILE_INDEX_ALLOC = %\n", cast(u32) IORING_FILE_INDEX_ALLOC);
    print("IORING_REGISTER_FILES_SKIP = %\n", IORING_REGISTER_FILES_SKIP);
    assert(IORING_OFF_SQ_RING == 0);
    assert(IORING_OFF_CQ_RING == 0x8000000);
    assert(IORING_OFF_SQES == 0x10000000);
    assert(cast(u32) IORING_FILE_INDEX_ALLOC == 0xffffffff);
    assert(IORING_REGISTER_FILES_SKIP == -2);
    print("ok\n");
}
