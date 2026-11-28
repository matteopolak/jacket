// Linux-only types and constants that the shared `POSIX` module lacks: epoll flags such as `EPOLLIN`,
// `inotify_event`, `input_event`, the io_uring records such as `io_uring_sqe`, and the `statx` timestamp
// record.

#assert OS == .LINUX, "Linux requires its documented native platform";

#load "declarations.jai";
