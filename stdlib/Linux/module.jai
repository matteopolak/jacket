// Linux-only types and constants that the shared `POSIX` module lacks: the `input_event` and `EV_`, `KEY_` and
// `BTN_` declarations of `linux/input.h`, the io_uring records such as `io_uring_sqe` and the calls that set one up,
// the typed [epoll_ctl] and [inotify_init].

#assert OS == .LINUX, "Linux requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
