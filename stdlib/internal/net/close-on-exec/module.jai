// `socket`, `accept` and `socketpair` for `Socket` and `POSIX`, giving descriptors that a program started later does
// not inherit: an inherited listener keeps its port taken, and an inherited connection stays open, until that program
// ends too. A program that means to pass one on clears `FD_CLOEXEC` with `fcntl`. Linux and Android set the flag as
// the descriptor is made; macOS has no way to, so it is set straight after.
Sockets :: #import "internal/bindings/posix/sockets";

#if OS == .MACOS || OS == .IOS {
    Files :: #import "internal/bindings/posix/files";

    Kind :: Sockets.SOCK;

    socket :: (domain: s32, type: Kind, protocol: Sockets.IPPROTO) -> s32 #c_call {
        return close_on_exec(Sockets.socket(domain, type, protocol));
    }

    accept :: (fd: s32, address: *Sockets.sockaddr, length: *Sockets.socklen_t) -> s32 #c_call {
        return close_on_exec(Sockets.accept(fd, address, length));
    }

    socketpair :: (domain: s32, type: Kind, protocol: Sockets.IPPROTO, fds: *[2] s32) -> s32 #c_call {
        if Sockets.socketpair(domain, type, protocol, fds) != 0 return -1;

        if close_on_exec(fds.*[0]) >= 0 {
            if close_on_exec(fds.*[1]) >= 0 return 0;
            Files.close(fds.*[0]);
        } else Files.close(fds.*[1]);

        return -1;
    }

    // `fd` with the flag set, or -1 with it closed when that fails. `fd` may be the -1 of the call that made it.
    close_on_exec :: (fd: s32) -> s32 #c_call {
        if fd < 0 return fd;
        if Files.fcntl(fd, Files.F_SETFD, Files.FD_CLOEXEC) == 0 return fd;

        Files.close(fd);

        return -1;
    }
} else {
    #if OS == .ANDROID Kind :: Sockets.SOCK;
    else Kind :: Sockets.__socket_type;

    socket :: (domain: s32, type: Kind, protocol: Sockets.IPPROTO) -> s32 #c_call {
        return Sockets.socket(domain, flagged(type), protocol);
    }

    accept :: (fd: s32, address: *Sockets.sockaddr, length: *Sockets.socklen_t) -> s32 #c_call {
        return Sockets.accept4(fd, address, length, flagged(cast(Kind) 0));
    }

    socketpair :: (domain: s32, type: Kind, protocol: Sockets.IPPROTO, fds: *[2] s32) -> s32 #c_call {
        #if OS == .ANDROID {
            return Sockets.socketpair(domain, flagged(type), protocol, fds.data);
        } else {
            return Sockets.socketpair(domain, flagged(type), protocol, fds);
        }
    }

    flagged :: (type: Kind) -> Kind #c_call {
        return cast(Kind) ((cast(u32) type) | (cast(u32) Kind.CLOEXEC));
    }
}

// `socketpair` as `POSIX` declares it: Android's takes a pointer to the first descriptor there.
#if OS == .ANDROID {
    posix_socketpair :: (domain: s32, type: Kind, protocol: Sockets.IPPROTO, fds: *s32) -> s32 #c_call {
        return Sockets.socketpair(domain, flagged(type), protocol, fds);
    }
} else {
    posix_socketpair :: socketpair;
}
