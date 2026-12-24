// The minimum rate a server holds a client to (`Server_Config.min_data_rate`), on top of the timeout on each read and
// write: a client that sends or takes a few bytes inside every timeout would otherwise hold its connection for good.
// Only time spent waiting on the client counts, so a handler that is busy, or a stream with nothing to send, is not
// measured.

#scope_module

// Milliseconds `bytes` are allowed at `rate` bytes a second.
rate_time :: (bytes: s64, rate: s64) -> s64 {
    return bytes * 1000 / rate;
}

// The limit for one operation: `timeout` (0 or less: none), or the `left` milliseconds the rate still allows if that
// is sooner.
paced_limit :: (timeout: s64, left: s64) -> s64 {
    allowed := max(left, 1);

    return ifx timeout > 0 then min(timeout, allowed) else allowed;
}

// What is left of `credit` after `bytes` took `elapsed` milliseconds to send. A send buffer takes bytes the client has
// not read, so what one write leaves over is never more than the grace period.
paced_credit :: (credit: s64, bytes: s64, elapsed: s64, rate: s64, grace: s64) -> s64 {
    return min(grace, credit + rate_time(bytes, rate) - elapsed);
}

// `Io.write` of `data` within `timeout` and the rate. `credit` starts at `grace` and belongs to one connection or
// response.
paced_write :: (writer: Io.Writer, data: [] u8, timeout: s64, rate: s64, grace: s64, credit: *s64) -> Io.Io_Error {
    error: Io.Io_Error;

    if rate <= 0 {
        Io.with_deadline(within(timeout), #code {
            _, error = Io.write(writer, data);
        });

        return error;
    }

    start := now_ms();
    limit := paced_limit(timeout, credit.* + rate_time(data.count, rate));

    Io.with_deadline(limit, #code {
        _, error = Io.write(writer, data);
    });

    credit.* = paced_credit(credit.*, data.count, now_ms() - start, rate, grace);

    return error;
}
