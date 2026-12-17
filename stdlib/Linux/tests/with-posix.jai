// test: only(.LINUX)
// A program that imports both Linux and POSIX sees one `epoll_create1`, one `epoll_event`, one `EPOLLIN` and one
// `IN_NONBLOCK`: Linux declares only what POSIX does not.
#import "Basic";
#import "Linux";
#import "POSIX";

main :: () {
    epoll := epoll_create1(0);

    assert(epoll >= 0);
    defer close(epoll);

    event: epoll_event;
    event.events = EPOLLIN | EPOLLET;
    event.data.fd = 0;
    print("events %\n", event.events);

    // The typed operation is Linux's; POSIX's takes the raw `s32`.
    // Descriptor 0 may be a file, which epoll refuses; the calls only have to resolve.
    epoll_ctl(epoll, .ADD, 0, *event);
    epoll_ctl(epoll, EPOLL_CTL_DEL, 0, *event);

    watcher := inotify_init(IN_NONBLOCK | IN_CLOEXEC);

    assert(watcher >= 0);
    defer close(watcher);
    print("ok\n");
}

// Ours: Linux binding generated from the kernel headers
//= exit 0
