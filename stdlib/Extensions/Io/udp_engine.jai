// What the backends need for datagrams: the record an `.SEND_TO` or `.RECV_FROM` operation points
// at (`op.buffer`), and the system calls around it. The record lives on the waiting fiber's stack,
// which stays until the operation completes.

#scope_module

#if OS == .MACOS || OS == .IOS E_MSGSIZE :: 40;
else #if OS == .WINDOWS E_MSGSIZE :: 10040;
else E_MSGSIZE :: 90;

Datagram :: struct {
    data: [] u8;
    // The destination of a send (length 0: the connected peer) or the sender of a receive.
    peer: Sock_Storage;
    peer_length: u32;

    #if OS == .WINDOWS {
        vector: Winsock.WSABUF;
        flags: u32;
        from_length: s32;
        truncated: bool;
    } else {
        message: Posix_Sockets.msghdr;
        vector: Posix_Types.iovec;
    }
}

// The portable error of a failed datagram operation whose system code is `code`.
datagram_error :: (error: Io_Error, code: s64) -> Io_Error {
    if error == .OTHER && code == E_MSGSIZE return .INVALID;

    // Windows calls an ICMP "port unreachable" a reset; elsewhere it is a refusal.
    #if OS == .WINDOWS {
        // A send too large for one datagram completes with ERROR_INVALID_USER_BUFFER.
        if error == .OTHER && code == 1784 return .INVALID;

        if error == .CONNECTION_RESET return .CONNECTION_REFUSED;
    }

    return error;
}

#if OS == .WINDOWS {
    datagram_prepare :: (datagram: *Datagram) {
        datagram.vector = .{ cast(u32) min(datagram.data.count, MAX_TRANSFER), datagram.data.data };
        datagram.from_length = cast(s32) datagram.peer_length;
    }

    datagram_truncated :: (datagram: *Datagram) -> bool {
        return datagram.truncated;
    }

    // `exclusive_use` keeps other programs off the port. A socket with no single peer also turns
    // off the reports that would make a receive fail because of an earlier send to a closed port.
    sys_prepare_datagram :: (fd: s64, connected: bool) -> s64 {
        if connected return 0;

        result := sys_set_option(fd, SOL_SOCKET, Winsock.SO_EXCLUSIVEADDRUSE, 1);
        if result < 0 return result;

        codes := u32.[SIO_UDP_CONNRESET, SIO_UDP_NETRESET];

        for codes {
            report: s32 = 0;
            returned: u32;

            if Winsock.WSAIoctl(as_socket(fd), it, *report, size_of(s32), null, 0, *returned, null, null) != 0 return -wsa_error();
        }

        return 0;
    }

    sys_connect_datagram :: (fd: s64, address: *Sock_Storage, length: u32) -> s64 {
        return wsa_checked(Winsock.connect(as_socket(fd), cast(*Winsock.sockaddr) address, cast(s32) length));
    }

    // Starts the overlapped call for `op`; true when it failed at once and `op` is done.
    iocp_datagram :: (op: *Op) -> bool {
        datagram := cast(*Datagram) op.buffer;
        socket := as_socket(op.handle.fd);
        peer := cast(*Winsock.sockaddr) *datagram.peer;

        if datagram.peer_length == 0 peer = null;

        if op.kind == .SEND_TO {
            result := Winsock.WSASendTo(socket, *datagram.vector, 1, null, 0, peer, datagram.from_length, *op.overlapped, null);

            return iocp_started(op, result == 0, wsa_error());
        }

        datagram.flags = 0;

        from_length := *datagram.from_length;
        if !peer from_length = null;

        result := Winsock.WSARecvFrom(socket, *datagram.vector, 1, null, *datagram.flags, peer, from_length, *op.overlapped, null);
        error := wsa_error();

        // A datagram cut short at once is a warning status, not a failure: its packet still comes.
        return iocp_started(op, result == 0 || error == E_MSGSIZE, error);
    }

    // The byte count, or negative error, of a finished receive.
    iocp_datagram_result :: (op: *Op, error: s64, bytes: u32) -> s64 {
        datagram := cast(*Datagram) op.buffer;

        if error == Windows_Api_Errors.ERROR_MORE_DATA || error == E_MSGSIZE {
            datagram.truncated = true;

            return datagram.vector.len;
        }

        if error != 0 return -error;

        return bytes;
    }

    // Only the readiness backends call these, and Windows has none.
    sys_send_datagram :: (fd: s64, datagram: *Datagram) -> s64 {
        return -E_UNSUPPORTED;
    }

    sys_receive_datagram :: (fd: s64, datagram: *Datagram) -> s64 {
        return -E_UNSUPPORTED;
    }
} else {
    datagram_prepare :: (datagram: *Datagram) {
        datagram.vector.iov_base = datagram.data.data;
        datagram.vector.iov_len = cast(Size) min(datagram.data.count, MAX_TRANSFER);

        datagram.message.msg_iov = *datagram.vector;
        datagram.message.msg_iovlen = 1;

        if datagram.peer_length {
            datagram.message.msg_name = *datagram.peer;
            datagram.message.msg_namelen = xx datagram.peer_length;
        }
    }

    datagram_truncated :: (datagram: *Datagram) -> bool {
        return (datagram.message.msg_flags & Posix_Sockets.MSG_TRUNC) != 0;
    }

    sys_prepare_datagram :: (fd: s64, connected: bool) -> s64 {
        return 0;
    }

    // Connecting a datagram socket only records the peer, so it never waits.
    sys_connect_datagram :: (fd: s64, address: *Sock_Storage, length: u32) -> s64 {
        return sys_connect(fd, address, length);
    }

    sys_send_datagram :: (fd: s64, datagram: *Datagram) -> s64 {
        while true {
            result := cast(s64) Posix_Sockets.sendmsg(cast(s32) fd, *datagram.message, xx 0);
            if result >= 0 return result;
            if errno_now() != E_INTR return -cast(s64) errno_now();
        }

        return 0;
    }

    sys_receive_datagram :: (fd: s64, datagram: *Datagram) -> s64 {
        while true {
            result := cast(s64) Posix_Sockets.recvmsg(cast(s32) fd, *datagram.message, xx 0);
            if result >= 0 return result;
            if errno_now() != E_INTR return -cast(s64) errno_now();
        }

        return 0;
    }
}
