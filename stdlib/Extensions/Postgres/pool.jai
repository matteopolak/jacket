// A pool of connections for the fibers of one scheduler, and transactions on pooled or plain
// connections.

// Sizing and recycling rules for a `Pool`. Times are in milliseconds.
Pool_Config :: struct {
    max_size := 10;
    // Kept open even when idle; opened in the background, so the first borrowers need not wait.
    min_idle := 0;
    // An idle connection older than this is closed (ms; negative: never).
    idle_timeout := 10 * 60_000;
    // A connection is closed after this long, less up to a tenth so that a fleet started together
    // does not reconnect together (ms; negative: never).
    max_lifetime := 30 * 60_000;
    // A connection idle for longer is checked with an empty Sync before it is handed out (ms;
    // negative: never).
    health_check_after := 30_000;
    // How long `acquire` waits for a free connection (ms; negative: no limit).
    acquire_timeout := 30_000;
}

// Belongs to one scheduler: create it, and use it, on the fibers of one `io_run` (with
// `io_run_threads`, one pool per thread). No locks are involved.
Pool :: struct {
    config: Config;
    settings: Pool_Config;
    // Idle connections, the most recently used last: they are handed out first, so the rest go
    // stale and are closed by `idle_timeout` when the load drops.
    idle: [..] Idle_Connection;
    // Connections open or being opened, idle or borrowed: at most `max_size`.
    open: s64;
    // A connection came back or a slot freed up.
    changed: Io.Condition;
    closed: bool;
    maintaining: bool; // the background fiber runs: the pool is not freed under it
    allocator: Allocator; // the creator's: what the pool and its connections keep is allocated here
    acquiring: s64; // fibers inside `take_connection`: the pool is not freed under them either
    thread_index: u32;
    maintainer: Io.Fiber_Handle;
}

// The config is copied. Nothing connects until the first `acquire`, or `min_idle` asks for it.
//
// - config: how to connect. It is copied.
// - settings: size and timeouts.
create_pool :: (config: Config, settings := Pool_Config.{}) -> *Pool, Pg_Error {
    if !Io.in_scheduler() return null, make_error(.USAGE, "Postgres calls must run on a fiber: call them inside Io.io_run");
    if settings.max_size < 1 return null, make_error(.CONFIG, "max_size must be at least 1");
    if settings.min_idle > settings.max_size return null, make_error(.CONFIG, "min_idle is more than max_size");

    pool := New(Pool);
    pool.allocator = context.allocator;
    pool.idle.allocator = pool.allocator;
    pool.config = copy_config(config);
    pool.settings = settings;
    pool.thread_index = context.thread_index;
    pool.maintaining = true;
    pool.maintainer = Io.spawn(maintain, pool);

    return pool, .{};
}

// Closes the idle connections now and shuts the pool down: the pool is freed once every borrowed
// connection is released.
//
// - pool: the pool.
close :: (pool: *Pool) {
    if !pool || pool.closed return;

    pool.closed = true;
    Io.cancel(pool.maintainer);

    for pool.idle close(it.connection);

    pool.open -= pool.idle.count;
    pool.idle.count = 0;
    Io.notify_all(*pool.changed);
    free_if_done(pool);
}

// A connection for this fiber alone, until `release`. Waits for one when `max_size` are in use,
// up to `acquire_timeout` (and any `Io.with_deadline` around the call).
//
// - pool: the pool.
acquire :: (pool: *Pool) -> *Connection, Pg_Error {
    if !pool return null, make_error(.USAGE, "no pool");
    if !Io.in_scheduler() return null, make_error(.USAGE, "Postgres calls must run on a fiber: call them inside Io.io_run");

    assert(pool.thread_index == context.thread_index, "Postgres: a pool is used from the thread that created it");

    c: *Connection;
    error: Pg_Error;

    Io.with_deadline(pool.settings.acquire_timeout, #code {
        c, error = take_connection(pool);
    });

    return c, error;
}

// Gives a connection back. One left inside a transaction is rolled back first; a broken one, or
// one past `max_lifetime`, is closed instead.
//
// The next borrower gets a session as it was after login: settings, the role, `listen`s, advisory
// locks, temporary tables, cursors and statements prepared under names of its own (`PREPARE`, `prepare`) are undone,
// by statements sent along with that borrower's first request. Statements the library prepared and cached are kept,
// except after a borrower that prepared its own.
//
// - pool: the pool.
// - c: a connection from `acquire` on this pool.
release :: (pool: *Pool, c: *Connection) {
    if !c return;

    assert(c.pool == pool, "Postgres: released a connection to a pool it does not come from");
    assert(!c.busy, "Postgres: released a connection while a request is running on it");

    if c.pipeline.active {
        // Statements or results left unread leave the session out of step.
        error := end_pipeline(*c.pipeline);
        if error.kind != .NONE c.broken = true;

    }

    drop_notifications(c);

    // Closing rolls the batch back; the next borrower's request would commit it.
    if c.batch_open c.broken = true;

    if !c.broken && c.status != .IDLE {
        // The borrower's deadline or cancel may have ended the transaction's work: finish anyway.
        Io.with_grace(c.cancel_timeout, #code {
            error := execute_script(c, "rollback");
            if error.kind != .NONE c.broken = true;
        });
    }

    // What the borrower left on the session is undone ahead of the next one's first request.
    if c.used {
        c.used = false;
        c.reset_due = true;
    }

    if pool.closed || c.broken || c.status != .IDLE || expired(pool, c) {
        drop(pool, c);
        return;
    }

    array_add(*pool.idle, .{ c, now_milliseconds() });
    Io.notify_one(*pool.changed);
}

// `set session authorization default` also leaves a role set with `set role`, and `reset all` puts back
// the settings the connection logged in with.
SESSION_RESET :: "set session authorization default; reset all; close all; unlisten *; select pg_advisory_unlock_all(); discard sequences; discard temp";

// Puts the reset of a connection that is due one at the front of `out`, which is empty between requests.
queue_session_reset :: (c: *Connection) {
    if !c.reset_due return;

    c.reset_due = false;

    // Still unsent from a request that failed before it could send.
    if c.reset_queued return;

    c.reset_queued = true;

    reset := SESSION_RESET;

    if c.own_statements {
        // Only all of them can be named from here, so the library's own go too and are prepared again.
        c.own_statements = false;
        reset = tprint("%; deallocate all", SESSION_RESET);
        forget_all_statements(*c.statements);
    }

    begin_message(c, #char "Q");
    put_cstring(*c.out, reset);
    end_message(c);
}

// Reads the answer to the reset up to its ReadyForQuery. A connection the server would not reset is
// not used further.
read_session_reset :: (c: *Connection) -> Pg_Error {
    failure: Pg_Error;

    while true {
        type, body, error := read_one_message(c);
        if error.kind != .NONE return error;

        // What the last borrower was listening for is not this one's.
        if type == #char "A" continue;
        if handle_async(c, type, body) continue;

        if type == #char "E" && failure.kind == .NONE failure = parse_server_error(body);
        if type == #char "Z" break;
    }

    c.reset_unread = false;

    if failure.kind != .NONE c.broken = true;

    return failure;
}

// A round trip that runs nothing: an empty Sync. Fails if the connection is dead.
//
// - c: the connection.
ping :: (c: *Connection) -> Pg_Error {
    error := begin_request(c, "");
    if error.kind != .NONE return error;

    defer c.busy = false;
    begin_message(c, #char "S");
    end_message(c);
    error = send(c);
    if error.kind != .NONE return error;

    while true {
        type, body, read_error := read_message(c);
        if read_error.kind != .NONE {
            recover_interrupted(c, read_error);
            return read_error;
        }

        if handle_async(c, type, body) continue;

        if type == #char "Z" {
            c.status = transaction_status(ifx body.count then body[0] else 0);
            return .{};
        }

        if type != #char "E" return protocol_error(c, tprint("unexpected message % after Sync", cast(string) u8.[type]));
    }

    return .{};
}

// Transaction isolation level for `transaction`.
Isolation :: enum u8 {
    DEFAULT; // the server's default_transaction_isolation
    READ_COMMITTED;
    REPEATABLE_READ;
    SERIALIZABLE;
}

// How `transaction` runs its body; `.{}` is a read-write transaction at the server's isolation
// level that runs the body once.
Transaction_Options :: struct {
    isolation := Isolation.DEFAULT;
    // How many more times to run the body after a serialization failure or deadlock.
    retries := 0;
    // Start the transaction READ ONLY.
    read_only := false;
}

// Runs `body` in a transaction on a connection from the pool. The transaction commits when `body`
// returns no error, and rolls back when it returns one (which comes out of `transaction`) or a
// statement in it failed. A serialization failure or deadlock (40001, 40P01) runs `body` again, up
// to `options.retries` more times, so `body` must be safe to repeat. `data` is passed through, as Jai
// procedures capture nothing.
//
// - pool: the pool to borrow a connection from.
// - data: passed to `body`.
// - body: the work, run on the transaction's connection.
// - options: isolation level, retries and READ ONLY; the default is the server's isolation level, no retry, read-write.
//
// ```jai,ignore
// Transfer :: struct { from: s64; to: s64; amount: s64; }
// error := Pg.transaction(pool, Transfer.{ 1, 2, 10 }, (tx: *Pg.Connection, t: Transfer) -> Pg.Pg_Error {
//     _, error := Pg.query_dynamic(tx, "update accounts set balance = balance - $1 where id = $2", t.amount, t.from);
//     if error.kind != .NONE return error;
//     _, error = Pg.query_dynamic(tx, "update accounts set balance = balance + $1 where id = $2", t.amount, t.to);
//     return error;
// }, .{ isolation = .SERIALIZABLE, retries = 3 });
// ```
//
// Not run: it needs a PostgreSQL server.
transaction :: (pool: *Pool, data: $T, body: (tx: *Connection, data: T) -> Pg_Error, options := Transaction_Options.{}) -> Pg_Error {
    c, error := acquire(pool);
    if error.kind != .NONE return error;

    defer release(pool, c);

    return transaction(c, data, body, options);
}

// `transaction` for a `body` that needs no `data`.
//
// - pool: the pool to borrow a connection from.
// - body: the work, run on the transaction's connection.
// - options: isolation level, retries and READ ONLY; the default is the server's isolation level, no retry, read-write.
transaction :: (pool: *Pool, body: (tx: *Connection) -> Pg_Error, options := Transaction_Options.{}) -> Pg_Error {
    return transaction(pool, body, (tx: *Connection, body: (tx: *Connection) -> Pg_Error) -> Pg_Error {
        return body(tx);
    }, options);
}

// The same on a connection of your own.
//
// - c: the connection. It must not be in a transaction.
// - data: passed to `body`.
// - body: the work, run on `c`.
// - options: isolation level, retries and READ ONLY; the default is the server's isolation level, no retry, read-write.
transaction :: (c: *Connection, data: $T, body: (tx: *Connection, data: T) -> Pg_Error, options := Transaction_Options.{}) -> Pg_Error {
    for attempt: 0..options.retries {
        error := begin_transaction(c, options.isolation, options.read_only);
        if error.kind != .NONE return error;

        error = body(c, data);

        result, retry := finish_transaction(c, *error, attempt < options.retries);
        if !retry return result;
    }

    return .{};
}

// `transaction` on your own connection, for a `body` that needs no `data`.
//
// - c: the connection. It must not be in a transaction.
// - body: the work, run on `c`.
// - options: isolation level, retries and READ ONLY; the default is the server's isolation level, no retry, read-write.
transaction :: (c: *Connection, body: (tx: *Connection) -> Pg_Error, options := Transaction_Options.{}) -> Pg_Error {
    return transaction(c, body, (tx: *Connection, body: (tx: *Connection) -> Pg_Error) -> Pg_Error {
        return body(tx);
    }, options);
}

#scope_module

take_connection :: (pool: *Pool) -> *Connection, Pg_Error {
    pool.acquiring += 1;

    defer {
        pool.acquiring -= 1;
        free_if_done(pool);
    }

    while true {
        if pool.closed return null, make_error(.USAGE, "the pool is closed");

        while pool.idle.count {
            entry := pop(*pool.idle);
            c := entry.connection;

            if expired(pool, c) || idle_too_long(pool, entry) {
                drop(pool, c);
                continue;
            }

            check_after := pool.settings.health_check_after;
            if check_after >= 0 && now_milliseconds() - entry.since > check_after {
                error := ping(c);
                if error.kind == .TIMED_OUT || error.kind == .CANCELED {
                    // The borrower ran out of time, not the connection.
                    array_add(*pool.idle, entry);
                    Io.notify_one(*pool.changed);
                    return null, error;
                }

                if error.kind != .NONE {
                    drop(pool, c);
                    continue;
                }
            }

            return c, .{};
        }

        if pool.open < pool.settings.max_size {
            pool.open += 1;
            c: *Connection;
            error: Pg_Error;

            {
                // The connection stays in the pool long after this borrower.
                push_allocator(pool.allocator);

                c, error = connect(pool.config);
            }

            if error.kind != .NONE {
                slot_freed(pool); // free for another try
                return null, error;
            }

            c.pool = pool;
            c.opened_at = now_milliseconds();

            return c, .{};
        }

        io := Io.wait(*pool.changed);
        if io == .TIMED_OUT return null, make_error(.TIMED_OUT, "no connection was free within acquire_timeout", io);
        if io != .NONE return null, io_failure(io, "the wait for a connection ended");
    }

    return null, .{};
}

drop :: (pool: *Pool, c: *Connection) {
    close(c, now = c.broken);
    slot_freed(pool);
}

// One connection fewer. The last one out of a closed pool frees it.
slot_freed :: (pool: *Pool) {
    pool.open -= 1;

    if pool.closed {
        free_if_done(pool);
        return;
    }

    Io.notify_one(*pool.changed);
}

// Frees a closed pool once nothing is left that would read it: no connection, no fiber.
free_if_done :: (pool: *Pool) {
    if pool.closed && pool.open == 0 && !pool.maintaining && !pool.acquiring free(pool);
}

free :: (pool: *Pool) {
    push_allocator(pool.allocator);

    array_free(pool.idle);
    free(*pool.config);
    // Not `free(pool)`: that is this procedure.
    free(cast(*void) pool);
}

LIFETIME_JITTER_DIVISOR :: 10;

// Past `max_lifetime`, less a jitter of up to a tenth: the backend's pid spreads connections
// opened together.
expired :: (pool: *Pool, c: *Connection) -> bool {
    lifetime := pool.settings.max_lifetime;
    if lifetime < 0 return false;

    jitter := ifx lifetime >= LIFETIME_JITTER_DIVISOR then (cast(s64) c.backend_pid) % (lifetime / LIFETIME_JITTER_DIVISOR) else 0;

    return now_milliseconds() - c.opened_at >= lifetime - jitter;
}

idle_too_long :: (pool: *Pool, entry: Idle_Connection) -> bool {
    timeout := pool.settings.idle_timeout;
    return timeout >= 0 && now_milliseconds() - entry.since >= timeout;
}

// Keeps `min_idle` connections open and closes the ones past their time, while the pool lives.
MAINTAIN_INTERVAL :: 1_000;

maintain :: (pool: *Pool) {
    defer {
        pool.maintaining = false;
        free_if_done(pool);
    }

    while !pool.closed {
        // Oldest first: the front of `idle` has waited longest.
        i := 0;
        while i < pool.idle.count && pool.idle.count > pool.settings.min_idle {
            entry := pool.idle[i];

            if expired(pool, entry.connection) || idle_too_long(pool, entry) {
                array_ordered_remove_by_index(*pool.idle, i);
                drop(pool, entry.connection);
                continue;
            }

            i += 1;
        }

        while !pool.closed && pool.idle.count < pool.settings.min_idle && pool.open < pool.settings.max_size {
            pool.open += 1;
            c, error := connect(pool.config);

            if error.kind != .NONE {
                slot_freed(pool);
                break; // try again later
            }

            if pool.closed {
                close(c);
                slot_freed(pool);
                break;
            }

            c.pool = pool;
            c.opened_at = now_milliseconds();
            // Oldest place: borrowers take the warm ones first.
            array_insert_at(*pool.idle, .{ c, now_milliseconds() }, 0);
            Io.notify_one(*pool.changed);
        }

        if Io.sleep(MAINTAIN_INTERVAL) != .NONE return; // canceled by free
    }
}

begin_transaction :: (c: *Connection, isolation: Isolation, read_only: bool) -> Pg_Error {
    if !c return make_error(.USAGE, "no connection");
    if c.status != .IDLE return make_error(.USAGE, "the connection is already in a transaction");

    sql := "begin";

    if isolation == {
        case .READ_COMMITTED; sql = "begin isolation level read committed";
        case .REPEATABLE_READ; sql = "begin isolation level repeatable read";
        case .SERIALIZABLE; sql = "begin isolation level serializable";
        case; // Other members deliberately do nothing.
    }

    if read_only sql = tprint("% read only", sql);

    return execute_script(c, sql);
}

// Commits, or rolls back after a failure. `retry` asks for another run of the body.
finish_transaction :: (c: *Connection, failure: *Pg_Error, can_retry: bool) -> Pg_Error, retry: bool {
    if failure.kind == .NONE && c.status == .IN_TRANSACTION {
        error := execute_script(c, "commit");
        if error.kind == .NONE return .{}, false;

        failure.* = error;
    }

    if failure.kind == .NONE && c.status == .IDLE {
        // The body committed or rolled back by itself.
        return .{}, false;
    }

    if c.status != .IDLE && !c.broken {
        Io.with_grace(c.cancel_timeout, #code {
            error := execute_script(c, "rollback");
            if error.kind != .NONE c.broken = true;
        });
    }

    if failure.kind == .NONE {
        failure.* = make_error(.SERVER, "a statement in the transaction failed, so it was rolled back");
        failure.code = .IN_FAILED_SQL_TRANSACTION;
    }

    if can_retry && !c.broken && (failure.code == .SERIALIZATION_FAILURE || failure.code == .DEADLOCK_DETECTED) {
        failure.* = .{};
        return .{}, true;
    }

    result := failure.*;

    failure.* = .{};

    return result, false;
}

#scope_module

// A pooled connection that is not in use, and since when.
Idle_Connection :: struct {
    connection: *Connection;
    since: s64; // milliseconds, monotonic
}

now_milliseconds :: () -> s64 {
    return to_milliseconds(current_time_monotonic());
}
