// test: only(.LINUX)
// `EPOLLNVAL`, the bit that marks a descriptor that is not open, is declared by the kernel header and is one value beside POSIX's `EPOLLIN`.
#import "Basic";
#import "Linux";
#import "POSIX";

main :: () {
    assert(EPOLLNVAL == POLLNVAL, "the bit is the poll one");

    events := EPOLLIN | EPOLLNVAL;

    assert(events & EPOLLNVAL != 0, "the bit is tested in an event mask");
    assert(EPOLLIN & EPOLLNVAL == 0, "it is its own bit");
    print("ok\n");
}

// Ours: Linux binding generated from the kernel headers
//= stdout
//| ok
