// test: only(.LINUX)
// The operations of io_uring are the members of `io_uring_op` and also constants under the C names of the kernel
// header, so `sqe.opcode = IORING_OP_CLOSE` compiles as it does in C and `io_uring_op.CLOSE` keeps working.
#import "Basic";
#import "Linux";

main :: () {
    sqe: io_uring_sqe;
    sqe.opcode = IORING_OP_CLOSE;
    assert(sqe.opcode == cast(u8) io_uring_op.CLOSE);
    sqe.opcode = IORING_OP_OPENAT;
    assert(sqe.opcode == cast(u8) io_uring_op.OPENAT);
    assert(IORING_OP_NOP == 0);
    print("close % openat %\n", IORING_OP_CLOSE, IORING_OP_OPENAT);
}
// Ours: Linux binding generated from the kernel headers
//= stdout
//| close 19 openat 18
