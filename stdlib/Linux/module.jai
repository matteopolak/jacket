// Linux-only types and constants that the shared `POSIX` module lacks: the `input_event` and `EV_`, `KEY_` and
// `BTN_` declarations of `linux/input.h`, the io_uring records such as `io_uring_sqe` and the calls that set one up,
// the typed [epoll_ctl] and [inotify_init].
//
// Each enumerator is also a constant under its C name, so `IORING_OP_CLOSE` and `io_uring_op.CLOSE` both work.

#assert OS == .LINUX, "Linux requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
