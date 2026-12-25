// Pipelining: send several statements without waiting for the answers, then read the answers in
// order. The semantics are libpq's pipeline mode.
//
// ```jai,ignore
// p, error := Pg.begin_pipeline(db);
// Pg.query_dynamic(p, "INSERT INTO log(line) VALUES ($1)", "one");
// Pg.query_dynamic(p, "SELECT count(*) FROM log");
// Pg.sync(p); // sends everything and ends the batch
// while true {
//     item, error := Pg.next_result(p);
//     defer Pg.free(*item);
//     if item.kind == .SYNC break;
//     // .RESULT: item.result holds the rows; .ERROR: item.error; .ABORTED: it was skipped
// }
// Pg.end_pipeline(p);
// ```
//
// Statements queue into the connection's output buffer. They leave on `sync`,
// `flush`, or when a result is read. The server runs the
// statements between two sync points as one implicit transaction (unless the pipeline opens its
// own), so the first error ends the batch: its statement reports the error, the rest of the batch
// reports `.ABORTED`, and the sync point reports `.SYNC`, after which the pipeline is usable again.
//
// A pipeline sends without reading. If it queues so much that the server's answers fill the
// socket buffers before the client reads any, both sides wait on each other; read results (or
// sync) every few hundred kilobytes of queued statements.

// What a pipeline reported next.
Pipeline_Kind :: enum u8 {
    NONE; // nothing is waiting for a result
    RESULT; // a statement finished: its rows and command tag, or what a prepare/describe/close did
    ROWS; // chunked rows mode: some rows of a statement that goes on (`result.partial`)
    ERROR; // the server rejected the statement: `error`
    ABORTED; // the statement was skipped because an earlier one of its batch failed
    SYNC; // a sync point was reached: the batch is over and the server is ready again
}

// What one queued statement or sync point turned into.
Pipeline_Result :: struct {
    kind: Pipeline_Kind;
    // For RESULT and ROW: the columns, rows and command tag. After a describe, only the columns.
    result: Result;
    // After `describe_prepared`: the types the server inferred for `$1`, `$2`, ...
    parameter_types: [] u32;
    error: Pg_Error; // for ERROR
}

// The kind of request queued in a pipeline.
Pipeline_Step :: enum u8 {
    QUERY; // Parse (unless prepared), Bind, Describe portal, Execute
    PREPARE;
    DESCRIBE_STATEMENT;
    DESCRIBE_PORTAL;
    CLOSE;
    SYNC;
}

// The pipeline of a connection (`begin_pipeline`). While it is active, the connection answers no
// other request.
Pipeline :: struct {
    connection: *Connection;
    active: bool;
    // A statement failed and its batch has not reached its sync point yet: the rest of the batch
    // is skipped.
    aborted: bool;

    steps: [..] Pipeline_Step; // queued, whose results are not all read; from `head` on
    head: s64;
    unsynced: s64; // statements queued since the last sync point
    chunk_rows: s64; // the statement being read delivers this many rows per result (0: all at once)
    tag_ready: bool; // the statement's last rows were delivered, and its command tag is in `current`
    current: Pipeline_Result; // the result being assembled: a deadline in the middle loses nothing

    queued: s64; // statements queued since `begin_pipeline`, sync points not counted
    read: s64; // of those, how many have their result read
    early: [..] Early_Result; // read on the way to a later typed result (`take`), not taken yet
}

// A queued typed statement whose answer is still to come: `take` it after queuing the rest. `R` is
// what `take` returns.
Pending :: struct(R: Type) {
    serial: s64;
}

// The answer to a statement queued with `queue` or `queue_execute`: its rows, or the count of rows
// it changed. The statements queued so far get a sync point first if they have none, so the batch
// ends. Pendings may be taken in any order; results read on the way are kept for their own `take`.
//
// - p: the pipeline the statement was queued on.
// - pending: what `queue` or `queue_execute` returned.
take :: (p: *Pipeline, pending: Pending($R)) -> R, Pg_Error {
    out: R;

    item, error := take_result(p, pending.serial);

    if error.kind != .NONE return out, error;

    #if R == s64 {
        out = item.result.rows_affected;
        free(*item.result);
    } else {
        out.result = item.result;
    }

    array_free(item.parameter_types);

    return out, .{};
}

// Starts pipeline mode on a connection. Entering again returns the same pipeline.
//
// - c: the connection.
begin_pipeline :: (c: *Connection) -> *Pipeline, Pg_Error {
    if !c return null, make_error(.USAGE, "no connection");
    if c.pipeline.active return *c.pipeline, .{};
    if c.broken return null, make_error(.CLOSED, "the connection was broken by an earlier failure");
    if c.busy return null, make_error(.USAGE, "the connection is in use by another fiber; borrow one per fiber from a pool");
    if !Io.in_scheduler() return null, make_error(.USAGE, "Postgres calls must run on a fiber: call them inside Io.io_run");

    c.used = true;
    queue_session_reset(c);

    p := *c.pipeline;
    p.* = .{ connection = c, active = true };
    p.steps.allocator = c.allocator;
    p.early.allocator = c.allocator;
    start_result(p);

    return p, .{};
}

// Ends pipeline mode. It fails, and the pipeline stays, while results are unread, or after an error
// without a sync point: the server would skip every later statement. Statements that succeeded
// without one stay in an open batch, which the connection's next request ends, and a pool closes a
// connection released with it.
//
// - p: the pipeline from `begin_pipeline`.
end_pipeline :: (p: *Pipeline) -> Pg_Error {
    if !p.active return .{};

    if p.head < p.steps.count || p.early.count return make_error(.USAGE, "cannot exit pipeline mode with uncollected results");
    if p.unsynced && p.aborted return make_error(.USAGE, "cannot exit pipeline mode after an error before a sync point: sync and read its result");
    // A session reset queued by `begin_pipeline` is not a statement: the connection's next request carries it.
    if p.connection.out.count && !p.connection.reset_queued return make_error(.USAGE, "cannot exit pipeline mode with unsent statements: flush or sync first");

    if p.unsynced p.connection.batch_open = true;

    free_pipeline(p);

    return .{};
}

// Statements waiting for their results, sync points included.
//
// - p: the pipeline from `begin_pipeline`.
unread :: (p: *Pipeline) -> s64 {
    return p.steps.count - p.head;
}

// Queues a statement with parameters `$1`, `$2`, ... from `args` (see `query_dynamic` for the types),
// results in text format.
//
// - p: the pipeline from `begin_pipeline`.
// - sql: one statement.
// - args: the parameter values, `$1` first.
query_dynamic :: (p: *Pipeline, sql: string, args: ..Any) -> Pg_Error {
    values := args; // `sql` is not a print format: keep it and `args` out of one call
    return queue_typed(p, sql, "", values, .TEXT);
}

// `query_dynamic` with results in binary format.
//
// - p: the pipeline from `begin_pipeline`.
// - sql: one statement.
// - args: the parameter values, `$1` first.
query_binary :: (p: *Pipeline, sql: string, args: ..Any) -> Pg_Error {
    values := args;
    return queue_typed(p, sql, "", values, .BINARY);
}

// Parameters that are already text: `values` in text format, `$1` first, and the OIDs to declare
// for them in `types` (0, or fewer than `values`, leaves the rest to the server).
Text_Params :: struct {
    types: [] u32;
    values: [] string;
}

// Queues a statement whose parameters are already text.
//
// - p: the pipeline from `begin_pipeline`.
// - sql: one statement.
// - params: the parameters in text format.
// - result_format: the format of the returned rows.
query_dynamic :: (p: *Pipeline, sql: string, params: Text_Params, result_format := Format.TEXT) -> Pg_Error {
    return queue_text(p, sql, "", params.types, params.values, result_format);
}

// Prepares a named statement. `types` are the parameter OIDs to declare.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the statement's name.
// - sql: one statement.
// - types: the parameter type OIDs.
prepare :: (p: *Pipeline, name: string, sql: string, types: [] u32 = .[]) -> Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return error;
    if contains_zero(name) || contains_zero(sql) return make_error(.USAGE, "the name or SQL holds a zero byte");

    put_parse(p.connection, name, sql, types);
    add_step(p, .PREPARE);

    if name.count p.connection.own_statements = true;

    return .{};
}

// Runs a prepared statement with `args` (see `query_dynamic`), results in text format.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the prepared statement's name.
// - args: the parameter values, `$1` first.
execute_prepared :: (p: *Pipeline, name: string, args: ..Any) -> Pg_Error {
    values := args;
    return queue_typed(p, "", name, values, .TEXT);
}

// Runs a prepared statement with parameters that are already text.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the prepared statement's name.
// - params: the parameters in text format; only `values` count.
// - result_format: the format of the returned rows.
execute_prepared :: (p: *Pipeline, name: string, params: Text_Params, result_format := Format.TEXT) -> Pg_Error {
    return queue_text(p, "", name, .[], params.values, result_format);
}

// The result of these four is `.RESULT`; a describe also fills `result.columns`, and a statement
// describe `parameter_types`.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the prepared statement's name.
describe_prepared :: (p: *Pipeline, name: string) -> Pg_Error {
    return queue_named(p, .DESCRIBE_STATEMENT, name);
}

// Queues a describe of a portal.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the portal's name.
describe_portal :: (p: *Pipeline, name: string) -> Pg_Error {
    return queue_named(p, .DESCRIBE_PORTAL, name);
}

// Closing a statement or portal that does not exist is not an error.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the prepared statement's name.
close_prepared :: (p: *Pipeline, name: string) -> Pg_Error {
    return queue_named(p, .CLOSE, name, #char "S");
}

// Queues a close of a portal.
//
// - p: the pipeline from `begin_pipeline`.
// - name: the portal's name.
close_portal :: (p: *Pipeline, name: string) -> Pg_Error {
    return queue_named(p, .CLOSE, name, #char "P");
}

// Whether `sync` also sends what is queued.
Sync_Mode :: enum u8 {
    SEND; // queue the sync point and send everything queued
    QUEUE_ONLY; // queue the sync point; `flush` or the next read sends it
}

// What `flush` asks of the server.
Flush_Mode :: enum u8 {
    SEND; // send what is queued
    SEND_AND_REQUEST; // also ask the server to send the answers so far, without ending the batch
}

// Queues a sync point: the batch since the last one ends, and the server runs it as one implicit
// transaction.
//
// - p: the pipeline from `begin_pipeline`.
// - mode: `.QUEUE_ONLY` leaves the sync point unsent; the default sends everything queued.
sync :: (p: *Pipeline, mode := Sync_Mode.SEND) -> Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return error;

    put_sync(p.connection);
    array_add(*p.steps, .SYNC);
    p.unsynced = 0;

    if mode == .QUEUE_ONLY return .{};

    return send(p.connection);
}

// Sends everything queued. With `.SEND_AND_REQUEST` the server is also asked to send the answers
// so far without ending the batch; without a sync point, a batch that fails is not rolled back
// before the next one.
//
// - p: the pipeline from `begin_pipeline`.
// - mode: what to ask of the server; the default only sends.
flush :: (p: *Pipeline, mode := Flush_Mode.SEND) -> Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return error;

    if mode == .SEND_AND_REQUEST put_flush(p.connection);

    return send(p.connection);
}

// Makes the next statement to be read deliver its rows `count` at a time (`.ROWS`; the last piece
// may have fewer), then end with a `.RESULT` that has no rows but the command tag, so a large
// result never has to fit in memory. It only works before the statement's first result is read,
// and returns false when it could not be set. Reverts at the statement's end.
//
// - p: the pipeline from `begin_pipeline`.
// - count: rows per result; one by default.
chunk_rows :: (p: *Pipeline, count := 1) -> bool {
    if !p.active || p.head >= p.steps.count || count < 1 return false;
    if p.steps[p.head] != .QUERY || p.current.result.row_count > 0 return false;

    p.chunk_rows = count;

    return true;
}

// Reads the result of the oldest queued statement or sync point, sending what is still unsent
// first. Blocks the fiber until the answer is in, within any `Io.with_deadline`: after a deadline
// the pipeline keeps what it had read, and the call can be repeated. The result's kind is NONE
// when nothing is queued. The returned error is for failures of the connection; the server's
// errors come as `.ERROR` results. Free the result with `free`.
//
// - p: the pipeline from `begin_pipeline`.
next_result :: (p: *Pipeline) -> Pipeline_Result, Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return .{}, error;

    if p.head >= p.steps.count return .{}, .{};

    c := p.connection;

    error = send(c);
    if error.kind != .NONE return .{}, error;

    while true {
        step := p.steps[p.head];

        if p.aborted && step != .SYNC {
            next_step(p);
            p.read += 1;

            return .{ kind = .ABORTED }, .{};
        }

        outcome := Outcome.DONE;

        if p.tag_ready {
            p.tag_ready = false;
            p.current.kind = .RESULT;
        } else {
            type, body, read_error := read_message(c);
            if read_error.kind != .NONE return .{}, read_error;
            if handle_async(c, type, body) continue;

            outcome, error = consume(p, step, type, body);
            if error.kind != .NONE return .{}, error;
            if outcome == .MORE continue;
        }

        item := p.current;

        p.current = .{};
        start_result(p);

        if item.kind != .ROWS && item.kind != .SYNC p.read += 1;

        if outcome == .DONE {
            next_step(p);
        } else if item.kind == .ROWS {
            // The statement goes on: its next rows need the columns too, and maybe its tag.
            p.current.result.columns = copy_columns(item.result.columns);
            p.current.result.returns_rows = true;

            if p.tag_ready {
                p.current.result.command = item.result.command;
                p.current.result.rows_affected = item.result.rows_affected;
                item.result.command = string.{};
                item.result.rows_affected = 0;
            }
        }

        return item, .{};
    }

    return .{}, .{};
}

// Frees a result from `next_result`.
//
// - item: the result. It is zeroed.
free :: (item: *Pipeline_Result) {
    free(*item.result);
    array_free(item.parameter_types);
    item.* = .{};
}

// Abandons the pipeline: `end_pipeline` for a pipeline that still has work, whatever its state. It asks the server to cancel what runs, reads and drops all answers
// up to the last sync point (queuing one if needed), and leaves pipeline mode. The connection
// breaks if the server does not finish within `cancel_timeout`.
//
// - p: the pipeline from `begin_pipeline`.
close :: (p: *Pipeline) {
    if !p.active return;

    c := p.connection;

    if !c.broken {
        if p.unsynced > 0 || c.out.count > 0 sync(p, .QUEUE_ONLY);

        syncs := 0;
        for p.head..p.steps.count - 1 if p.steps[it] == .SYNC syncs += 1;

        recovered := false;

        Io.with_grace(c.cancel_timeout, #code {
            if send(c).kind == .NONE {
                send_cancel_request(c); // whether it worked shows in the drain below
                recovered = true;

                for 1..syncs {
                    if !drain_to_ready(c) {
                        recovered = false;
                        break;
                    }
                }
            }
        });

        if !recovered c.broken = true;
    }

    free_pipeline(p);
}

// Describes a prepared statement by name, without a pipeline (Describe, Sync).
//
// - c: the connection.
// - name: the prepared statement's name.
describe_prepared :: (c: *Connection, name: string) -> Statement_Info, Pg_Error {
    item, error := run_named(c, .DESCRIBE_STATEMENT, name);
    if error.kind != .NONE return .{}, error;

    info := Statement_Info.{ parameter_types = item.parameter_types, columns = item.result.columns };

    // The info owns these now.
    item.parameter_types = .[];
    item.result.columns = .[];
    free(*item);

    return info, .{};
}

// Describes a portal (a cursor, say) by name: the columns it returns.
//
// - c: the connection.
// - name: the portal's name.
describe_portal :: (c: *Connection, name: string) -> Statement_Info, Pg_Error {
    item, error := run_named(c, .DESCRIBE_PORTAL, name);
    if error.kind != .NONE return .{}, error;

    info := Statement_Info.{ columns = item.result.columns };

    item.result.columns = .[];
    free(*item);

    return info, .{};
}

// Drops a prepared statement by name. One that does not exist is not an error.
//
// - c: the connection.
// - name: the prepared statement's name.
close_prepared :: (c: *Connection, name: string) -> Pg_Error {
    item, error := run_named(c, .CLOSE, name, #char "S");
    free(*item);

    return error;
}

// Drops a portal by name. One that does not exist is not an error.
//
// - c: the connection.
// - name: the portal's name.
close_portal :: (c: *Connection, name: string) -> Pg_Error {
    item, error := run_named(c, .CLOSE, name, #char "P");
    free(*item);

    return error;
}

#scope_module

Outcome :: enum u8 {
    MORE; // the statement has more messages
    EMIT; // return `current`, and stay on the same statement
    DONE; // return `current`: the statement is over
}

check_queue :: (p: *Pipeline) -> Pg_Error {
    if !p.active return make_error(.USAGE, "the connection is not in pipeline mode");
    if p.connection.broken return make_error(.CLOSED, "the connection was broken by an earlier failure");
    if !Io.in_scheduler() return make_error(.USAGE, "Postgres calls must run on a fiber: call them inside Io.io_run");

    return .{};
}

start_result :: (p: *Pipeline) {
    p.current = .{};
    p.current.result.allocator = context.allocator;
    p.current.result.json_options = p.connection.json_options;
}

add_step :: (p: *Pipeline, step: Pipeline_Step) {
    array_add(*p.steps, step);
    p.unsynced += 1;
    p.queued += 1;
}

// Once every queued statement's result is read and taken, reads the sync points left (the ones
// `take` queued among them), so the pipeline can exit. With results still unread it reads nothing.
read_trailing_syncs :: (p: *Pipeline) -> Pg_Error {
    if p.read < p.queued || p.early.count return .{};

    while p.head < p.steps.count && p.steps[p.head] == .SYNC {
        item, error := next_result(p);
        free(*item);
        if error.kind != .NONE return error;
    }

    return .{};
}

// The result of queued statement `serial`, as a RESULT: errors and skips become the error.
take_result :: (p: *Pipeline, serial: s64) -> Pipeline_Result, Pg_Error {
    found := -1;

    for p.early if it.serial == serial {
        found = it_index;
        break;
    }

    if found >= 0 {
        item := p.early[found].item;

        array_ordered_remove_by_index(*p.early, found);

        error := read_trailing_syncs(p);
        if error.kind != .NONE {
            free(*item);
            return .{}, error;
        }

        return result_or_error(item);
    }

    if serial < p.read || serial >= p.queued return .{}, make_error(.USAGE, "that statement's result was already taken, or it belongs to another pipeline");

    if p.unsynced {
        error := sync(p, .QUEUE_ONLY);
        if error.kind != .NONE return .{}, error;
    }

    while true {
        item, error := next_result(p);

        if error.kind != .NONE {
            free(*item);
            return .{}, error;
        }

        if item.kind == .SYNC continue;
        if item.kind == .NONE return .{}, make_error(.USAGE, "the pipeline has no result left for that statement");

        if item.kind == .ROWS {
            free(*item);
            return .{}, make_error(.USAGE, "a typed statement cannot be read in chunked rows mode");
        }

        if p.read - 1 == serial {
            error = read_trailing_syncs(p);
            if error.kind != .NONE {
                free(*item);
                return .{}, error;
            }

            return result_or_error(item);
        }

        array_add(*p.early, .{ serial = p.read - 1, item = item });
    }

    return .{}, .{};
}

result_or_error :: (item: Pipeline_Result) -> Pipeline_Result, Pg_Error {
    if item.kind == .RESULT return item, .{};

    copy := item;
    error := copy.error;

    copy.error = .{};
    free(*copy);

    if item.kind == .ABORTED return .{}, make_error(.ABORTED, "skipped: an earlier statement of its pipeline batch failed");

    return .{}, error;
}

next_step :: (p: *Pipeline) {
    p.head += 1;
    p.chunk_rows = 0;

    if p.head >= p.steps.count {
        p.steps.count = 0;
        p.head = 0;
    }
}

free_pipeline :: (p: *Pipeline) {
    free(*p.current);
    for *p.early free(*it.item);

    array_free(p.early);
    array_free(p.steps);
    p.* = .{};
}

copy_columns :: (columns: [] Column) -> [] Column {
    copy := NewArray(columns.count, Column);

    for columns {
        copy[it_index] = it;
        copy[it_index].name = copy_string(it.name);
    }

    return copy;
}

queue_typed :: (p: *Pipeline, sql: string, statement: string, args: [] Any, result_format: Format) -> Pg_Error {
    params, argument_error := encode_arguments(args);

    return queue_encoded(p, sql, statement, params, argument_error, result_format);
}

// Queues a statement whose arguments are encoded already; `argument_error` is why they were not.
queue_encoded :: (p: *Pipeline, sql: string, statement: string, params: [] Param, argument_error: Pg_Error, result_format: Format) -> Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return error;
    if contains_zero(sql) || contains_zero(statement) return make_error(.USAGE, "the name or SQL holds a zero byte");
    if argument_error.kind != .NONE return argument_error;

    types := NewArray(params.count, u32,, temp);

    for params types[it_index] = it.oid;

    queue_query(p, sql, statement, types, params, result_format);

    return .{};
}

queue_text :: (p: *Pipeline, sql: string, statement: string, types: [] u32, values: [] string, result_format: Format) -> Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return error;
    if values.count > 65535 return make_error(.USAGE, "% parameters; Postgres allows at most 65535", values.count);
    if contains_zero(sql) || contains_zero(statement) return make_error(.USAGE, "the name or SQL holds a zero byte");

    params := NewArray(values.count, Param,, temp);

    for values {
        if contains_zero(it) return make_error(.USAGE, "parameter $% holds a zero byte", it_index + 1);
        params[it_index] = .{ format = .TEXT, data = it };
    }

    queue_query(p, sql, statement, types, params, result_format);

    return .{};
}

// Parse (when there is SQL), Bind, Describe and Execute: one statement with a row description.
queue_query :: (p: *Pipeline, sql: string, statement: string, types: [] u32, params: [] Param, result_format: Format) {
    c := p.connection;

    if sql put_parse(c, statement, sql, types);

    put_bind(c, "", statement, params, result_format);
    put_describe(c, #char "P", "");
    put_execute(c, "", 0);
    add_step(p, .QUERY);
}

queue_named :: (p: *Pipeline, step: Pipeline_Step, name: string, kind := #char "S") -> Pg_Error {
    error := check_queue(p);
    if error.kind != .NONE return error;
    if contains_zero(name) return make_error(.USAGE, "the name holds a zero byte");

    if step == .CLOSE {
        put_close(p.connection, cast(u8) kind, name);
    } else {
        put_describe(p.connection, ifx step == .DESCRIBE_STATEMENT then #char "S" else #char "P", name);
    }

    add_step(p, step);

    return .{};
}

// Takes the messages of one statement and says whether the result is complete.
consume :: (p: *Pipeline, step: Pipeline_Step, type: u8, body: [] u8) -> Outcome, Pg_Error {
    c := p.connection;
    out := *p.current;

    if type == #char "E" {
        free(*out.result);
        out.kind = .ERROR;
        out.error = parse_server_error(body);
        p.aborted = true;

        // An error while syncing (a commit that fails) comes before the sync's own answer.
        if step == .SYNC return .EMIT, .{};

        return .DONE, .{};
    }

    if step == {
        case .SYNC;
            if type != #char "Z" return .MORE, unexpected(c, type, "a sync point");

            c.status = transaction_status(ifx body.count then body[0] else 0);
            p.aborted = false;
            out.kind = .SYNC;

            return .DONE, .{};
        case .PREPARE;
            if type != #char "1" return .MORE, unexpected(c, type, "a prepare");

            out.kind = .RESULT;

            return .DONE, .{};
        case .CLOSE;
            if type != #char "3" return .MORE, unexpected(c, type, "a close");

            out.kind = .RESULT;

            return .DONE, .{};
        case .DESCRIBE_STATEMENT; #through;
        case .DESCRIBE_PORTAL;
            return consume_describe(p, step, type, body);
        case .QUERY;
            return consume_query(p, type, body);
    }

    return .MORE, .{};
}

consume_describe :: (p: *Pipeline, step: Pipeline_Step, type: u8, body: [] u8) -> Outcome, Pg_Error {
    c := p.connection;
    out := *p.current;

    if type == {
        case #char "t";
            if step != .DESCRIBE_STATEMENT return .MORE, unexpected(c, type, "a portal description");

            r := Cursor.{ data = body };
            count := cast(s64) get_u16(*r);

            array_free(out.parameter_types);
            out.parameter_types = NewArray(count, u32);
            for *out.parameter_types it.* = get_u32(*r);

            if r.bad return .MORE, protocol_error(c, "a malformed ParameterDescription");
        case #char "T";
            error := read_columns(c, *out.result, body);
            if error.kind != .NONE return .MORE, error;

            out.result.returns_rows = true;
            out.kind = .RESULT;

            return .DONE, .{};
        case #char "n";
            out.kind = .RESULT;

            return .DONE, .{};
        case;
            return .MORE, unexpected(c, type, "a description");
    }

    return .MORE, .{};
}

consume_query :: (p: *Pipeline, type: u8, body: [] u8) -> Outcome, Pg_Error {
    c := p.connection;
    out := *p.current;

    if type == {
        case #char "1"; #through;
        case #char "2"; #through;
        case #char "n";
        case #char "T";
            error := read_columns(c, *out.result, body);
            if error.kind != .NONE return .MORE, error;

            out.result.returns_rows = true;
        case #char "D";
            error := read_row(c, *out.result, body);
            if error.kind != .NONE return .MORE, error;

            if p.chunk_rows > 0 && out.result.row_count >= p.chunk_rows {
                out.kind = .ROWS;
                out.result.partial = true;
                return .EMIT, .{};
            }
        case #char "C";
            r := Cursor.{ data = body };
            tag := get_cstring(*r);

            free(out.result.command);
            out.result.command = copy_string(tag);
            out.result.rows_affected = rows_in_tag(tag);
            out.kind = .RESULT;

            if p.chunk_rows > 0 && out.result.row_count > 0 {
                // The rows left over go first; the tag follows on its own.
                out.kind = .ROWS;
                out.result.partial = true;
                p.tag_ready = true;

                return .EMIT, .{};
            }

            return .DONE, .{};
        case #char "I"; #through;
        case #char "s";
            // No statement to tag: an empty query, or a portal that stopped at its row limit.
            out.kind = .RESULT;

            return .DONE, .{};
        case #char "G"; #through;
        case #char "H"; #through;
        case #char "W";
            // As in libpq, the connection ends: a COPY would need the rest of the pipeline.
            return .MORE, protocol_error(c, "COPY in a pipeline is not supported, aborting connection");
        case;
            return .MORE, unexpected(c, type, "a statement");
    }

    return .MORE, .{};
}

unexpected :: (c: *Connection, type: u8, what: string) -> Pg_Error {
    return protocol_error(c, tprint("unexpected message % during %", cast(string) u8.[type], what));
}

// One statement run outside any pipeline: it, a Sync, and both answers.
run_named :: (c: *Connection, step: Pipeline_Step, name: string, kind := #char "S") -> Pipeline_Result, Pg_Error {
    if c && c.pipeline.active return .{}, make_error(.USAGE, "synchronous command execution functions are not allowed in pipeline mode");

    p, error := begin_pipeline(c);
    if error.kind != .NONE return .{}, error;

    error = queue_named(p, step, name, kind);
    if error.kind == .NONE error = sync(p);

    item: Pipeline_Result;

    if error.kind == .NONE item, error = next_result(p);

    if error.kind == .NONE {
        sync: Pipeline_Result;
        sync, error = next_result(p);
        free(*sync);
    }

    if error.kind != .NONE {
        free(*item);
        close(p);

        return .{}, error;
    }

    end_pipeline(p);

    if item.kind == .ERROR {
        failure := item.error;

        item.error = .{};
        free(*item);

        return .{}, failure;
    }

    return item, .{};
}

#scope_module

Early_Result :: struct {
    serial: s64;
    item: Pipeline_Result;
}
