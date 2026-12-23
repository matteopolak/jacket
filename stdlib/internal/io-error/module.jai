// Why an operation on Extensions/Io failed. It lives apart from that module so that Extensions/Http
// keeps the same `Client_Error` on WebAssembly, where Io, which needs fibers, is left out.

Io_Error :: enum u8 {
    NONE;
    // `cancel` was called for this fiber, now or earlier.
    CANCELED;
    // The channel was closed (and, for a receive, is empty), or the handle was closed while the
    // fiber waited on it.
    CLOSED;
    // The `with_deadline` limit passed.
    TIMED_OUT;
    // `read_full` hit the end of the stream before it had everything.
    END_OF_FILE;
    CONNECTION_RESET;
    CONNECTION_REFUSED;
    CONNECTION_ABORTED;
    BROKEN_PIPE;
    NOT_CONNECTED;
    ADDRESS_IN_USE;
    ADDRESS_UNAVAILABLE;
    NETWORK_UNREACHABLE;
    HOST_UNREACHABLE;
    NOT_FOUND;
    ALREADY_EXISTS;
    PERMISSION_DENIED;
    INVALID;
    NO_SPACE;
    TOO_MANY_OPEN_FILES;
    IS_A_DIRECTORY;
    // This system has no implementation yet (IO on Windows), or the operation does not apply.
    UNSUPPORTED;
    // The name could not be resolved.
    RESOLVE_FAILED;
    // A UDP datagram was larger than the buffer; its first bytes are there.
    TRUNCATED;
    // Anything else; see `platform_code()`.
    OTHER;
    // There was no memory for what `read_all` was reading.
    OUT_OF_MEMORY;
}
