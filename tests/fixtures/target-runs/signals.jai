#import "Basic";
#import "POSIX";

check :: () -> bool {
    set, old: sigset_t;

    assert(sigemptyset(*set) == 0 && sigaddset(*set, SIGUSR1) == 0, "sigaddset");
    assert(sigismember(*set, SIGUSR1) == 1 && sigismember(*set, SIGCHLD) == 0, "sigismember");
    assert(pthread_sigmask(SIG_BLOCK, *set, *old) == 0, "block");
    pending: sigset_t;

    assert(raise(SIGUSR1) == 0 && sigpending(*pending) == 0, "raise");
    assert(sigismember(*pending, SIGUSR1) == 1, "pending");
    signal: s32;

    assert(sigwait(*set, *signal) == 0 && signal == SIGUSR1, "sigwait");
    assert(pthread_sigmask(SIG_SETMASK, *old, null) == 0, "restore");
    assert(kill(getpid(), 0) == 0, "kill");

    fds: [2] s32;

    #if OS != .LINUX {
        assert(pipe(*fds) == 0 && fcntl(fds[0], F_SETFL, cast(s32) O_NONBLOCK) == 0, "pipe");
    } else {
        assert(pipe2(*fds, O_NONBLOCK) == 0, "pipe2");
    }

    assert(fcntl(fds[0], F_GETFL) & O_NONBLOCK != 0, "F_GETFL");
    byte: u8;

    assert(read(fds[0], *byte, 1) == -1 && errno() == EAGAIN, "a nonblocking read");
    close(fds[0]);
    close(fds[1]);
    print("signals ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
