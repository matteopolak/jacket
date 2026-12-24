// The Windows backends: I/O completion ports for sockets, and for files either the same port
// (`.IOCP`) or, on Windows 11 22H2 and newer, an IoRing (`.IORING`, in engine_ioring.jai).
//
// One completion port per scheduler thread. Every operation is an overlapped call that carries the
// address of its `Op` (the OVERLAPPED is the first member of `Op`, so a completion packet's
// pointer is the operation). The calls are always made with the plain "queue a packet when done"
// behaviour, never "skip the packet on success", so an operation has exactly one way to finish:
// its packet arrives in `iocp_wait`. A call that fails at once (no packet will come) finishes in
// `iocp_submit` instead.
//
//   accept   AcceptEx, on a socket made ahead of time
//   connect  ConnectEx, on a socket bound to the wildcard address first
//   recv     WSARecv
//   send     WSASend, at most SEND_CHUNK bytes at a time
//   read     ReadFile with the offset in the OVERLAPPED (or the IoRing)
//   write    WriteFile likewise
//   cancel   CancelIoEx; the operation still completes, with the abort status
//   close    CancelIoEx for the whole handle, then closesocket/CloseHandle; operations waiting on it
//            complete with the abort status
//
// A packet's status is the NTSTATUS in OVERLAPPED.Internal, read from the dequeued entry rather
// than asked of the (possibly already closed) handle, and turned into a Win32 error with
// RtlNtStatusToDosError. Helper threads (name lookups, the IoRing's event) wake a scheduler by
// posting a packet with no OVERLAPPED and a key (`KEY_WAKE`, `KEY_RING`).

#scope_module

// What the Windows engine keeps. The fields exist everywhere so that `Engine` has one shape.
Iocp_State :: struct {
    port: s64;
    accept_ex: *void;
    connect_ex: *void;

    // The IoRing, when files use one (0 otherwise), its completion event, and the thread that turns
    // the event into a packet on the port. The thread starts at the first file operation.
    ring: s64;
    ring_event: s64;
    stop_event: s64;
    ring_thread: Thread.Thread;
    ring_thread_started: bool;
    ring_inflight: s64;
    ring_dirty: bool;
    // File operations waiting for room in the ring's queue.
    backlog_head: *Op;
    backlog_tail: *Op;
}

#if OS == .WINDOWS {
    // Completion packets dequeued per call.
    ENTRIES :: 64;

    // Creates the completion port and, when `request` allows it, the IoRing for files.
    iocp_start :: (engine: *Engine, request: Backend) {
        state := New(Iocp_State);

        engine.iocp = state;
        engine.backend = .IOCP;

        // Never undone: the last `WSACleanup` closes every socket of the process, those a program keeps from one
        // `io_run` to the next included.
        wsa_data: Winsock.WSADATA;

        started := Winsock.WSAStartup(0x0202, *wsa_data);

        if started != 0 {
            log_error("Io: Winsock did not start (error %)", started);
            exit(1);
        }

        state.port = cast(s64) Windows_Api.CreateIoCompletionPort(Windows_Api.INVALID_HANDLE_VALUE, null, 0, 1);
        assert(state.port != 0, "Io: could not create a completion port");

        // AcceptEx and ConnectEx are not exported by name; the system hands out their addresses.
        socket := Winsock.WSASocketW(AF_INET, .STREAM, .TCP, null, 0, Winsock.WSA_FLAG_OVERLAPPED);

        assert(socket != Winsock.INVALID_SOCKET, "Io: could not create a socket");

        state.accept_ex = win_extension(socket, GUID_ACCEPT_EX);
        state.connect_ex = win_extension(socket, GUID_CONNECT_EX);
        Winsock.closesocket(socket);

        assert(state.accept_ex != null && state.connect_ex != null, "Io: Winsock has no AcceptEx/ConnectEx");

        if request == .IO_URING || request == .EPOLL || request == .KQUEUE refuse_backend(request, "Windows does not have it");

        // Files go through the IoRing unless completion ports were asked for or the ring is not there.
        if request != .IOCP {
            reason := ring_open(state);

            if reason == "" {
                engine.backend = .IORING;
            } else if request == .IORING {
                refuse_backend(request, reason);
            } else {
                // Nothing was asked for: completion ports for files too, with the reason on record.
                engine.fallback_reason = reason;
            }
        }
    }

    // Closes the IoRing and the completion port and frees the engine state.
    iocp_stop :: (engine: *Engine) {
        state := engine.iocp;
        if !state return;

        ring_close(state);

        Windows_Api.CloseHandle(as_handle(state.port));

        free(state);
        engine.iocp = null;
    }

    // Wakes the scheduler that owns `port` from any thread.
    iocp_post :: (port: s64, key: u64) {
        Windows_Api.PostQueuedCompletionStatus(as_handle(port), 0, key, null);
    }

    // Finishes `op` at once with the Win32 error `error` (negated into the result).
    iocp_fail :: (op: *Op, error: s64) -> bool {
        op.result = -error;
        op.state = .DONE;

        return true;
    }

    // After an overlapped call: the packet will come if it succeeded or is pending.
    iocp_started :: (op: *Op, succeeded: bool, error: s64) -> bool {
        if succeeded || error == Windows_Api_Errors.ERROR_IO_PENDING return false;

        return iocp_fail(op, error);
    }

    // Counts the operation on the handle of `op` and makes the handle report to this scheduler's port. A handle tied
    // to another `io_run` is moved; one that another `io_run` still has operations out on cannot be, and the
    // operation fails. The count is taken first, so only one `io_run` at a time gets to move a handle.
    iocp_claim :: (scheduler: *Scheduler, engine: *Engine, op: *Op) -> bool {
        use := port_use(op.handle.fd);
        run := scheduler.run & 0xffff_ffff;

        while true {
            old := atomic_load(use);
            tied := old >> 32;

            if !tied return true;

            pending := old & 0xffff_ffff;

            if tied != run && pending {
                iocp_fail(op, E_INVAL);

                return false;
            }

            if !compare_and_swap(use, old, port_use_of(run, pending + 1)) continue;

            if tied == run return true;

            error := move_to_port(op.handle.fd, engine.iocp.port);

            if error {
                atomic_store(use, old);
                iocp_fail(op, error);

                return false;
            }

            return true;
        }

        return true;
    }

    // The operation `iocp_claim` counted is over. The count of a handle closed since is gone: the number may be
    // another handle's by now, with operations of its own.
    iocp_release :: (scheduler: *Scheduler, op: *Op) {
        if !handle_is_open(op.handle) return;

        use := port_use(op.handle.fd);

        while true {
            old := atomic_load(use);

            if old >> 32 != scheduler.run & 0xffff_ffff || !(old & 0xffff_ffff) return;

            if compare_and_swap(use, old, old - 1) return;
        }
    }

    // Starts `op`. True: it finished now (the result is set). False: its packet will arrive.
    iocp_submit :: (scheduler: *Scheduler, engine: *Engine, op: *Op) -> bool {
        // A close starts nothing, and the IoRing reports on its own.
        if op.kind == .CLOSE || (engine.iocp.ring != 0 && op.handle.kind == .FILE && (op.kind == .READ || op.kind == .WRITE)) return iocp_begin(scheduler, engine, op);

        if !iocp_claim(scheduler, engine, op) return true;

        done := iocp_begin(scheduler, engine, op);

        if done iocp_release(scheduler, op);

        return done;
    }

    iocp_begin :: (scheduler: *Scheduler, engine: *Engine, op: *Op) -> bool {
        state := engine.iocp;
        socket := as_socket(op.handle.fd);

        op.overlapped = .{};

        if op.kind == {
            case .CLOSE;
                // Reads and writes the ring still owns must not lose their file.
                if op.handle.kind == .FILE && state.ring_inflight > 0 ring_wait_idle(scheduler, engine);

                op.result = sys_close_handle(op.handle);
                op.state = .DONE;

                return true;

            case .ACCEPT;
                return iocp_accept(state, op);

            case .CONNECT;
                return iocp_connect(state, op);

            case .RECV;
                buffer := Winsock.WSABUF.{ cast(u32) min(op.length, MAX_TRANSFER), cast(*u8) op.buffer };
                flags: u32;

                result := Winsock.WSARecv(socket, *buffer, 1, null, *flags, *op.overlapped, null);

                return iocp_started(op, result == 0, wsa_error());

            case .WAIT_READABLE;
                // A receive of no bytes completes when a real one would not wait: data, the end
                // of the stream or an error.
                buffer := Winsock.WSABUF.{ 0, cast(*u8) *op.address };
                flags: u32;

                result := Winsock.WSARecv(socket, *buffer, 1, null, *flags, *op.overlapped, null);

                return iocp_started(op, result == 0, wsa_error());

            case .SEND;
                buffer := Winsock.WSABUF.{ cast(u32) min(op.length, SEND_CHUNK), cast(*u8) op.buffer };

                result := Winsock.WSASend(socket, *buffer, 1, null, 0, *op.overlapped, null);

                return iocp_started(op, result == 0, wsa_error());

            case .SEND_TO; #through;
            case .RECV_FROM;
                return iocp_datagram(op);

            case .READ; #through;
            case .WRITE;
                if state.ring != 0 && op.handle.kind == .FILE return ring_submit(scheduler, engine, op);

                return iocp_file(op);
        }

        return iocp_fail(op, E_INVAL);
    }

    // Starts an AcceptEx on the listener; true when it failed at once and the op is already done.
    iocp_accept :: (state: *Iocp_State, op: *Op) -> bool {
        // The socket that will be the connection must exist before AcceptEx, in the listener's family.
        name: Sock_Storage;

        result := sys_socket_name(op.handle.fd, *name, false);

        if result < 0 return iocp_fail(op, -result);

        family := cast(s32) (cast(*u8) *name)[0];

        socket := sys_socket(family, true);

        if socket < 0 return iocp_fail(op, -socket);

        op.aux = socket;

        call := cast(LPFN_ACCEPTEX) state.accept_ex;
        received: u32;

        succeeded := call(as_socket(op.handle.fd), as_socket(socket), *op.address, 0, ACCEPT_ADDRESS_BYTES, ACCEPT_ADDRESS_BYTES, *received, *op.overlapped) != 0;
        error := wsa_error();

        if iocp_started(op, succeeded, error) {
            Winsock.closesocket(as_socket(socket));

            return true;
        }

        return false;
    }

    // Binds the socket and starts a ConnectEx; true when it failed at once and the op is already done.
    iocp_connect :: (state: *Iocp_State, op: *Op) -> bool {
        // ConnectEx wants the socket bound first.
        wildcard: Sock_Storage;

        family := (cast(*u8) *op.address)[0];

        (cast(*u8) *wildcard)[0] = family;

        length: u32 = SOCKADDR_IN_SIZE;
        if family == AF_INET6 length = SOCKADDR_IN6_SIZE;

        result := sys_bind(op.handle.fd, *wildcard, length);
        if result < 0 return iocp_fail(op, -result);

        call := cast(LPFN_CONNECTEX) state.connect_ex;

        succeeded := call(as_socket(op.handle.fd), cast(*Winsock.sockaddr) *op.address, cast(s32) op.address_length, null, 0, null, *op.overlapped) != 0;
        error := wsa_error();

        return iocp_started(op, succeeded, error);
    }

    // The file offset goes into the OVERLAPPED. A negative one means the end of the file (for
    // appending handles, which only have FILE_APPEND_DATA access) or the start.
    iocp_file :: (op: *Op) -> bool {
        offset := op.offset;

        if offset < 0 {
            if op.kind == .WRITE offset = -1;
            else offset = 0;
        }

        op.overlapped.Offset = cast(u32) (offset & 0xffff_ffff);
        op.overlapped.OffsetHigh = cast(u32) ((offset >> 32) & 0xffff_ffff);

        count := cast(u32) min(op.length, MAX_TRANSFER);
        succeeded: bool;

        if op.kind == .READ succeeded = Windows_Api.ReadFile(as_handle(op.handle.fd), op.buffer, count, null, *op.overlapped) != 0;
        else succeeded = Windows_Api.WriteFile(as_handle(op.handle.fd), op.buffer, count, null, *op.overlapped) != 0;

        error := win_error();

        // A read that starts at or beyond the end is a normal end of file.
        if !succeeded && error == Windows_Api_Errors.ERROR_HANDLE_EOF {
            op.result = 0;
            op.state = .DONE;

            return true;
        }

        return iocp_started(op, succeeded, error);
    }

    // Asks Windows to cancel the op's I/O; IoRing file operations run to the end instead.
    iocp_cancel :: (scheduler: *Scheduler, engine: *Engine, op: *Op) {
        // File operations in an IoRing run to the end.
        if op.uncancelable return;

        Windows_Api.CancelIoEx(as_handle(op.handle.fd), *op.overlapped);
    }

    // Takes packets for up to `timeout` nanoseconds (forever if negative), finishing operations.
    iocp_wait :: (scheduler: *Scheduler, engine: *Engine, timeout: s64) {
        state := engine.iocp;

        if state.ring != 0 {
            ring_flush(state);
            ring_drain(scheduler, engine);
        }

        milliseconds: u32 = Windows_Api.INFINITE;
        if timeout >= 0 milliseconds = cast(u32) min((timeout + NANOSECONDS_PER_MILLISECOND - 1) / NANOSECONDS_PER_MILLISECOND, 0x7fff_fff0);

        // A lost event must never hang a fiber: while the ring owns operations, look at it now and then.
        if state.ring_inflight > 0 && milliseconds > RING_POLL_MILLISECONDS milliseconds = RING_POLL_MILLISECONDS;

        entries: [ENTRIES] Windows_Api.OVERLAPPED_ENTRY;
        removed: u32;

        if Windows_Api.GetQueuedCompletionStatusEx(as_handle(state.port), entries.data, ENTRIES, *removed, milliseconds, 0) == 0 {
            error := win_error();

            // The extended call reports a timeout as either code, depending on the Windows version.
            assert(error == Windows_Api_Errors.WAIT_TIMEOUT || error == Windows_Api_Errors.ERROR_TIMEOUT, "Io: GetQueuedCompletionStatusEx failed (%)", error);

            return;
        }

        for 0..cast(s64) removed - 1 {
            entry := *entries[it];

            if !entry.lpOverlapped {
                if entry.lpCompletionKey == KEY_WAKE {
                    if scheduler.waker wake_collect(scheduler);
                } else if entry.lpCompletionKey == KEY_RING {
                    ring_drain(scheduler, engine);
                }

                continue;
            }

            iocp_complete(scheduler, engine, cast(*Op) entry.lpOverlapped, cast,trunc(s32) entry.Internal, entry.dwNumberOfBytesTransferred);
        }
    }

    // The packet of `op` arrived with this NTSTATUS and byte count.
    iocp_complete :: (scheduler: *Scheduler, engine: *Engine, op: *Op, status: s32, bytes: u32) {
        iocp_release(scheduler, op);

        error := win_status_error(status);
        result: s64;

        if op.kind == {
            case .ACCEPT;
                if error == 0 {
                    // Makes getsockname/getpeername/shutdown work on the new socket.
                    listener := as_socket(op.handle.fd);
                    Winsock.setsockopt(as_socket(op.aux), SOL_SOCKET, SO_UPDATE_ACCEPT_CONTEXT, cast(*u8) *listener, size_of(SOCKET));

                    result = op.aux;
                } else {
                    Winsock.closesocket(as_socket(op.aux));

                    result = -error;
                }

            case .CLOSE;
                // Close finishes in iocp_submit and never owns a completion packet.
                assert(false, "a synchronous close reached the IOCP completion queue");
                return;

            case .CONNECT;
                if error == 0 {
                    Winsock.setsockopt(as_socket(op.handle.fd), SOL_SOCKET, SO_UPDATE_CONNECT_CONTEXT, null, 0);

                    result = 0;
                } else {
                    result = -error;
                }

            case .WAIT_READABLE;
                // A failed connection is readable too: the receive that follows reports why.
                result = ifx error == E_CANCELED then -error else 0;

            case .RECV_FROM;
                result = iocp_datagram_result(op, error, bytes);

            case .SEND_TO; #through;
            case .RECV; #through;
            case .SEND; #through;
            case .READ; #through;
            case .WRITE;
                if error == 0 result = bytes;
                else if error == Windows_Api_Errors.ERROR_HANDLE_EOF result = 0;
                else if bytes > 0 && error == E_CANCELED result = bytes;
                else result = -error;
        }

        finish_op(scheduler, op, result);
    }
} else {
    // Does nothing: the IOCP engine exists only on Windows.
    iocp_start :: (engine: *Engine, request: Backend) {}
    // Does nothing: the IOCP engine exists only on Windows.
    iocp_stop :: (engine: *Engine) {}

    // Finishes `op` at once as unsupported: the IOCP engine exists only on Windows.
    iocp_submit :: (scheduler: *Scheduler, engine: *Engine, op: *Op) -> bool {
        op.result = -E_UNSUPPORTED;
        op.state = .DONE;

        return true;
    }

    // Does nothing: the IOCP engine exists only on Windows.
    iocp_cancel :: (scheduler: *Scheduler, engine: *Engine, op: *Op) {}
    // Does nothing: the IOCP engine exists only on Windows.
    iocp_wait :: (scheduler: *Scheduler, engine: *Engine, timeout: s64) {}
    // Does nothing: the IOCP engine exists only on Windows.
    iocp_post :: (port: s64, key: u64) {}
}
