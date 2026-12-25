// The Win32 side of processes: creation, pipes with overlapped reads, and waiting. It works on the
// handles in the `Process` records directly.
#scope_module

native_launch :: (child: *Process, arguments: [] string, working_directory := "", capture := false, kill_on_parent_exit := true, quote_arguments := true, environment: [] string = .[]) -> bool {
    if child.info.hProcess || valid_handle(child.job_handle) || valid_handle(child.input.handle) || valid_handle(child.output.handle) || valid_handle(child.error.handle) return false;
    if arguments.count == 0 || arguments[0].count == 0 return false;

    if holds_zero_byte(arguments, working_directory, environment) {
        report_launch_failure(arguments[0], ERROR_INVALID_PARAMETER);
        return false;
    }

    command_builder: String_Builder;

    defer free_buffers(*command_builder);

    for argument, i: arguments {
        if i > 0 append(*command_builder, cast(u8) 32);
        if quote_arguments append_quoted(*command_builder, argument);
        else append(*command_builder, argument);
    }

    if command_builder.failed return false;

    command_text := builder_to_string(*command_builder);

    defer free(command_text);
    command := Text.to_utf16(command_text);

    defer free(command);
    if !command return false;

    command_length: s64;
    while command[command_length] != 0 command_length += 1;
    if command_length >= 32767 return false;

    block: [..] u16;

    defer array_free(block);

    if environment.count {
        ok: bool;
        block, ok = environment_block(environment);
        if !ok return false;
    }

    directory: *u16;

    if working_directory.count > 0 {
        directory = Text.to_utf16(working_directory); // a `\\?\` form would not lift Windows' limit
        if !directory return false;
    }

    defer free(directory);

    result: Process;
    committed := false;

    defer if !committed native_destroy(*result);
    clients: [3] Windows_Api.HANDLE;

    defer for handle: clients if valid_handle(handle) checked_close(handle);
    startup: Startup_Extended;
    startup.info.cb = cast(u32) size_of(Windows_Api.STARTUPINFOW);
    attribute_memory: *void;
    attributes_initialized := false;

    defer {
        if attributes_initialized Windows_Api.DeleteProcThreadAttributeList(attribute_memory);
        free(attribute_memory);
    }

    // Declared after the other clean-up so that it runs first, while the error of the failed call is still the last one.
    failure: u32;
    explained := false; // The reason is logged already.

    defer if !committed && !explained report_launch_failure(arguments[0], failure);

    flags: u32 = 4; // CREATE_SUSPENDED, until job ownership has been established.
    inherit: Windows_Api.BOOL;

    if capture {
        ok: bool;
        ok, clients[0] = pipe_pair(*result.input, true);
        if !ok return false;

        ok, clients[1] = pipe_pair(*result.output, false);
        if !ok return false;

        ok, clients[2] = pipe_pair(*result.error, false);
        if !ok return false;

        startup.info.hStdInput = clients[0];
        startup.info.hStdOutput = clients[1];
        startup.info.hStdError = clients[2];
        startup.info.dwFlags = 0x100;
        startup.info.cb = cast(u32) size_of(Startup_Extended);
        bytes: u64;
        sized := Windows_Api.InitializeProcThreadAttributeList(null, 1, 0, *bytes);

        if sized == 0 && Windows_Api.GetLastError() != ERROR_INSUFFICIENT_BUFFER return false;
        if bytes == 0 || bytes > 0x7fffffffffffffff return false;

        attribute_memory = alloc(cast(s64) bytes);
        if !attribute_memory return false;
        if Windows_Api.InitializeProcThreadAttributeList(attribute_memory, 1, 0, *bytes) == 0 return false;

        attributes_initialized = true;
        if Windows_Api.UpdateProcThreadAttribute(attribute_memory, 0, 0x20002, clients.data, 3 * size_of(Windows_Api.HANDLE), null, null) == 0 return false;

        startup.attributes = attribute_memory;
        flags |= 0x80000; // EXTENDED_STARTUPINFO_PRESENT: inherit exactly these three handles.
        inherit = 1;
    } else {
        result.input.eof = true;
        result.output.eof = true;
        result.error.eof = true;
    }

    if kill_on_parent_exit {
        result.job_handle = Windows_Api.CreateJobObjectA(null, null);
        if !result.job_handle return false;

        limits: Windows_Api.JOBOBJECT_EXTENDED_LIMIT_INFORMATION;
        limits.BasicLimitInformation.LimitFlags = 0x2000;
        if Windows_Api.SetInformationJobObject(result.job_handle, .ExtendedLimitInformation, *limits, cast(u32) size_of(type_of(limits))) == 0 return false;
    }

    if block.count flags |= 0x400; // CREATE_UNICODE_ENVIRONMENT

    process: Windows_Api.PROCESS_INFORMATION;
    if Windows_Api.CreateProcessW(null, command, null, null, inherit, flags, ifx block.count then block.data else null, directory, *startup.info, *process) == 0 {
        failure = Windows_Api.GetLastError();

        if failure == 267 && Text.log_refused_working_folder(working_directory, arguments[0]) { // ERROR_DIRECTORY
            explained = true;
            Windows_Api.SetLastError(xx failure); // The logger may have changed it.
        }

        return false;
    }

    result.info = process;

    if valid_handle(result.job_handle) && Windows_Api.AssignProcessToJobObject(result.job_handle, result.info.hProcess) == 0 {
        failure = Windows_Api.GetLastError();
        terminate_and_wait(result.info.hProcess);
        return false;
    }

    if Windows_Api.ResumeThread(process.hThread) == -1 {
        failure = Windows_Api.GetLastError();
        terminate_and_wait(result.info.hProcess);
        return false;
    }

    child.* = result;
    committed = true;

    return true;
}

native_wait :: (child: *Process, timeout_ms: s64 = -1) -> success: bool, done: bool, exit_code: u32 {
    if !child.info.hProcess return false, false, 0;

    handles := Windows_Api.HANDLE.[child.info.hProcess];
    status := wait_handles(1, handles.data, timeout_ms);

    if status == Windows_Errors.WAIT_TIMEOUT return true, false, 0;
    if status != 0 return false, false, 0;

    code: u32;
    if Windows_Api.GetExitCodeProcess(child.info.hProcess, *code) == 0 return false, false, 0;

    return true, true, code;
}

native_terminate :: (child: *Process) -> bool {
    if !child.info.hProcess return false;

    ok, done := native_wait(child, 0);
    if !ok return false;
    if done return true;

    return Windows_Api.TerminateProcess(child.info.hProcess, 1) != 0;
}

native_close_input :: (child: *Process) {
    close_stream(*child.input);
}

native_initialize_pipe :: (pipe: *Process.Pipe, is_input: bool) -> success: bool, client_handle: Windows_Api.HANDLE = Windows_Api.INVALID_HANDLE_VALUE {
    return pipe_pair(pipe, is_input);
}

native_destroy_pipe :: (pipe: *Process.Pipe) {
    close_stream(pipe);
}

native_read_pipe :: (pipe: *Process.Pipe, buffer: [] u8) -> success: bool, bytes_read: int {
    ok, count := begin_read(pipe, buffer);
    finished, extra := finish_read(pipe);
    return ok && finished, count + extra;
}

native_destroy :: (child: *Process) {
    close_stream(*child.input);
    close_stream(*child.output);
    close_stream(*child.error);

    if valid_handle(child.job_handle) {
        checked_close(child.job_handle);
        child.job_handle = Windows_Api.INVALID_HANDLE_VALUE;
    }

    if child.info.hThread checked_close(child.info.hThread);
    if child.info.hProcess checked_close(child.info.hProcess);

    child.info = .{};
}

native_write_input :: (child: *Process, data: [] u8) -> bool, s64 {
    stream := *child.input;
    if !valid_handle(stream.handle) return false, 0;
    // Nothing to send succeeds whatever state the pipe is in, as it does where pipes are file descriptors.
    if data.count == 0 return true, 0;
    if stream.eof || operation_state(stream).pending return false, 0;

    total: s64;
    while total < data.count {
        reset_operation(stream);
        chunk := cast(u32) min(data.count - total, 0x7fffffff);
        written: u32;
        ok := Windows_Api.WriteFile(stream.handle, data.data + total, chunk, null, stream.overlapped);

        if ok == 0 {
            if Windows_Api.GetLastError() != Windows_Errors.ERROR_IO_PENDING return false, total;

            operation_state(stream).pending = true;

            if Windows_Api.GetOverlappedResult(stream.handle, stream.overlapped, *written, 1) == 0 {
                operation_state(stream).pending = false;
                return false, total;
            }

            operation_state(stream).pending = false;
        } else if Windows_Api.GetOverlappedResult(stream.handle, stream.overlapped, *written, 0) == 0 return false, total;

        total += written;
        if written == 0 return false, total;
    }

    return true, total;
}

native_read_pair :: (child: *Process, output: [] u8, error: [] u8, timeout_ms: s64 = -1) -> bool, s64, s64 {
    out_ok, out_count := begin_read(*child.output, output);
    err_ok, err_count := begin_read(*child.error, error);
    handles: [2] Windows_Api.HANDLE;
    count: u32;

    if has_pending(*child.output) {
        handles[count] = child.output.overlapped.hEvent;
        count += 1;
    }

    if has_pending(*child.error) {
        handles[count] = child.error.overlapped.hEvent;
        count += 1;
    }

    waited := true;

    if count > 0 && out_count == 0 && err_count == 0 && out_ok && err_ok {
        status := wait_handles(count, handles.data, timeout_ms);
        waited = status < count || status == Windows_Errors.WAIT_TIMEOUT;
    }

    out_finished, out_extra := finish_read(*child.output);
    err_finished, err_extra := finish_read(*child.error);

    return out_ok && err_ok && waited && out_finished && err_finished, out_count + out_extra, err_count + err_extra;
}

#scope_module
Text :: #import "internal/files/windows-text";

// The environment of a child as `CreateProcessW` takes it: this program's variables with `overrides` ("NAME=value") replacing or
// added to them, as UTF-16 entries each ended by a zero, sorted by name without regard to case, and one more zero at the end.
// Fails on an override without a name or an `=`, or text that is not valid.
environment_block :: (overrides: [] string) -> [..] u16, bool {
    block: [..] u16;
    entries: [..] string;

    defer {
        for entries free(it);
        array_free(entries);
    }

    for overrides {
        if variable_name(it).count == 0 return block, false;
    }

    inherited := Windows_Api.GetEnvironmentStringsW();
    if !inherited return block, false;

    defer Windows_Api.FreeEnvironmentStringsW(inherited);
    cursor := inherited;

    while cursor.* != 0 {
        length: s64;

        while cursor[length] != 0 length += 1;

        text, ok := Text.utf8_text(cursor, length);
        if !ok return block, false;

        replaced := false;

        for overrides {
            if names_equal(variable_name(text), variable_name(it)) replaced = true;
        }

        if replaced free(text);
        else array_add(*entries, text);

        cursor += length + 1;
    }

    for override, i: overrides {
        // The last of two with one name wins.
        later := false;

        for j: i + 1..overrides.count - 1 {
            if names_equal(variable_name(overrides[j]), variable_name(override)) later = true;
        }

        if !later array_add(*entries, copy_string(override));
    }

    // Insertion sort: an environment has tens of entries.
    for 1..entries.count - 1 {
        held := entries[it];
        place := it;

        while place > 0 && names_order(variable_name(held), variable_name(entries[place - 1])) < 0 {
            entries[place] = entries[place - 1];
            place -= 1;
        }

        entries[place] = held;
    }

    for entries {
        units := Text.to_utf16(it);
        if !units return block, false;

        length: s64;

        while units[length] != 0 length += 1;

        for 0..length array_add(*block, units[it]); // with the zero

        free(units);
    }

    array_add(*block, cast(u16) 0);

    return block, true;
}

// The name of "NAME=value". A name may itself start with `=` (the drive variables `=C:`), so the search starts at the second character.
variable_name :: (entry: string) -> string {
    name := entry;
    name.count = 0;

    for entry {
        if it_index > 0 && it == #char "=" {
            name.count = it_index;
            return name;
        }
    }

    return name;
}

fold_letter :: (c: u8) -> u8 {
    if c >= #char "a" && c <= #char "z" return c - 32;
    return c;
}

names_order :: (a: string, b: string) -> s64 {
    for 0..min(a.count, b.count) - 1 {
        x := fold_letter(a[it]);
        y := fold_letter(b[it]);

        if x != y return ifx x < y then -1 else 1;
    }

    if a.count == b.count return 0;

    return ifx a.count < b.count then -1 else 1;
}

names_equal :: (a: string, b: string) -> bool {
    return names_order(a, b) == 0;
}

Startup_Extended :: struct {
    info: Windows_Api.STARTUPINFOW;
    attributes: *void;
}

#assert size_of(Windows_Api.OVERLAPPED) == 32;
#assert size_of(Windows_Api.STARTUPINFOW) == 104;
#assert size_of(Startup_Extended) == 112;
#assert size_of(Windows_Api.PROCESS_INFORMATION) == 24;
#assert size_of(Windows_Api.SECURITY_ATTRIBUTES) == 24;
#assert size_of(Windows_Api.JOBOBJECT_EXTENDED_LIMIT_INFORMATION) == 144;

pipe_counter: s64;

Operation_State :: struct {
    native: Windows_Api.OVERLAPPED;
    allocator: Allocator;
    pending: bool;
}

operation_state :: (stream: *Process.Pipe) -> *Operation_State {
    assert(stream.overlapped != null, "pipe has no overlapped state");
    // Native state is the first member, so the public pointer has a stable address.
    return cast(*Operation_State) stream.overlapped;
}

has_pending :: (stream: *Process.Pipe) -> bool {
    return stream.overlapped != null && operation_state(stream).pending;
}

valid_handle :: (handle: Windows_Api.HANDLE) -> bool {
    return handle != null && handle != Windows_Api.INVALID_HANDLE_VALUE;
}

checked_close :: (handle: Windows_Api.HANDLE) {
    closed := Windows_Api.CloseHandle(handle);
    assert(closed != 0, "Windows process handle cleanup failed");
}

wait_handles :: (count: u32, handles: *Windows_Api.HANDLE, milliseconds: s64) -> u32 {
    if milliseconds == 0 return Windows_Api.WaitForMultipleObjects(count, handles, 0, 0);
    if milliseconds < 0 return Windows_Api.WaitForMultipleObjects(count, handles, 0, 0xffffffff);

    remaining := milliseconds;

    while remaining > 0 {
        // INFINITE reserves one DWORD value. Repeat finite chunks rather than
        // truncating a public 64-bit timeout to the native wait's range.
        chunk := cast(u32) min(remaining, cast(s64) 0xfffffffe);
        status := Windows_Api.WaitForMultipleObjects(count, handles, 0, chunk);

        if status != Windows_Errors.WAIT_TIMEOUT return status;

        remaining -= chunk;
    }

    // Every finite chunk returned WAIT_TIMEOUT; the requested budget is spent.
    return 258;
}

terminate_and_wait :: (process: Windows_Api.HANDLE) {
    if Windows_Api.TerminateProcess(process, 1) == 0 {
        stopped := Windows_Api.WaitForSingleObject(process, 0);
        assert(stopped == 0, "failed to terminate partially initialized process");
    }

    collected := Windows_Api.WaitForSingleObject(process, 0xffffffff);

    assert(collected == 0, "failed to collect partially initialized process");
}

pipe_pair :: (stream: *Process.Pipe, is_input: bool) -> bool, Windows_Api.HANDLE {
    if valid_handle(stream.handle) || stream.overlapped return false, Windows_Api.INVALID_HANDLE_VALUE;

    owner := context.allocator;
    state := cast(*Operation_State) owner.proc(.ALLOCATE, size_of(Operation_State), 0, null, owner.data);

    if !state return false, Windows_Api.INVALID_HANDLE_VALUE;

    state.* = .{};
    state.allocator = owner;
    stream.overlapped = *state.native;
    stream.eof = false;
    committed := false;

    defer if !committed close_stream(stream);
    _, serial := compare_and_swap(*pipe_counter, cast(s64) 0, cast(s64) 0);

    while true {
        assert(serial < 0x7fffffffffffffff, "process pipe serial exhausted");
        advanced, old := compare_and_swap(*pipe_counter, serial, serial + 1);
        if advanced break;
        serial = old;
    }

    // Under `LOCAL\`: the only pipe names a process in an AppContainer may create. The counter's address is in the name
    // because one process can hold several programs, each with its own count: those a compiler runs at compile time.
    name := Text.to_utf16(tprint("\\\\.\\pipe\\LOCAL\\cleanroom-io-%-%-%", Windows_Api.GetCurrentProcessId(), cast(u64) *pipe_counter, serial));

    defer free(name);
    access: u32 = 1; // PIPE_ACCESS_INBOUND: parent reads child's output.
    client_access: u32 = Windows_Api.GENERIC_WRITE;

    if is_input {
        access = 2;
        client_access = Windows_Api.GENERIC_READ;
    }

    stream.handle = Windows_Api.CreateNamedPipeW(name, access | Windows_Api.FILE_FLAG_OVERLAPPED | 0x80000, 8, 1, 65536, 65536, 0, null);
    if !valid_handle(stream.handle) return false, Windows_Api.INVALID_HANDLE_VALUE;

    stream.overlapped.hEvent = Windows_Api.CreateEventW(null, 1, 0, null);
    if !stream.overlapped.hEvent return false, Windows_Api.INVALID_HANDLE_VALUE;

    security := Windows_Api.SECURITY_ATTRIBUTES.{ cast(u32) size_of(Windows_Api.SECURITY_ATTRIBUTES), null, 1 };
    client := Windows_Api.CreateFileW(name, client_access, 0, *security, Windows_Api.OPEN_EXISTING, 0, null);

    if !valid_handle(client) return false, Windows_Api.INVALID_HANDLE_VALUE;

    connected := Windows_Api.ConnectNamedPipe(stream.handle, stream.overlapped);
    if connected == 0 {
        code := Windows_Api.GetLastError();
        if code == Windows_Errors.ERROR_IO_PENDING {
            transferred: u32;
            connected = Windows_Api.GetOverlappedResult(stream.handle, stream.overlapped, *transferred, 1);
        } else if code == Windows_Errors.ERROR_PIPE_CONNECTED connected = 1;

        if connected == 0 {
            checked_close(client);
            return false, Windows_Api.INVALID_HANDLE_VALUE;
        }
    }

    committed = true;

    return true, client;
}

reset_operation :: (stream: *Process.Pipe) {
    assert(!operation_state(stream).pending, "pipe operation is still pending");
    event := stream.overlapped.hEvent;

    stream.overlapped.* = .{};
    stream.overlapped.hEvent = event;
    reset := Windows_Api.ResetEvent(event);

    assert(reset != 0, "pipe event reset failed");
}

close_stream :: (stream: *Process.Pipe) {
    assert(!has_pending(stream), "cannot destroy a pipe with outstanding I/O");
    if valid_handle(stream.handle) checked_close(stream.handle);

    if stream.overlapped {
        if stream.overlapped.hEvent checked_close(stream.overlapped.hEvent);
        state := operation_state(stream);
        owner := state.allocator;
        owner.proc(.FREE, 0, size_of(Operation_State), state, owner.data);
    }

    stream.* = .{};
    stream.eof = true;
}

begin_read :: (stream: *Process.Pipe, buffer: [] u8) -> bool, s64 {
    if stream.eof || buffer.count == 0 return true, 0;
    if !valid_handle(stream.handle) return false, 0;

    reset_operation(stream);
    received: u32;
    ok := Windows_Api.ReadFile(stream.handle, buffer.data, cast(u32) min(buffer.count, 0x7fffffff), null, stream.overlapped);

    if ok != 0 {
        if Windows_Api.GetOverlappedResult(stream.handle, stream.overlapped, *received, 0) == 0 return false, 0;
        return true, received;
    }

    code := Windows_Api.GetLastError();
    if code == Windows_Errors.ERROR_BROKEN_PIPE {
        stream.eof = true;
        return true, 0;
    }

    if code != Windows_Errors.ERROR_IO_PENDING return false, 0;

    operation_state(stream).pending = true;

    return true, 0;
}

finish_read :: (stream: *Process.Pipe) -> bool, s64 {
    if !has_pending(stream) return true, 0;

    received: u32;
    ok := Windows_Api.GetOverlappedResult(stream.handle, stream.overlapped, *received, 0);
    code := Windows_Api.GetLastError();

    if ok == 0 && code == ERROR_IO_INCOMPLETE {
        canceled := Windows_Api.CancelIoEx(stream.handle, stream.overlapped);

        assert(canceled != 0 || Windows_Api.GetLastError() == ERROR_NOT_FOUND, "pipe cancellation failed");
        // Cancellation is asynchronous: drain completion before returning the
        // caller's buffer, even when timeout wins the race with arriving bytes.
        ok = Windows_Api.GetOverlappedResult(stream.handle, stream.overlapped, *received, 1);
        code = Windows_Api.GetLastError();
    }

    operation_state(stream).pending = false;

    if ok != 0 return true, received;

    if code == Windows_Errors.ERROR_BROKEN_PIPE stream.eof = true;
    if code == Windows_Errors.ERROR_BROKEN_PIPE || code == ERROR_OPERATION_ABORTED return true, 0;

    return false, 0;
}

#scope_file
ERROR_INVALID_PARAMETER :: 87;
ERROR_INSUFFICIENT_BUFFER :: 122;
ERROR_OPERATION_ABORTED :: 995;
ERROR_IO_INCOMPLETE :: 996;
ERROR_NOT_FOUND :: 1168;

// Logs why `program` could not be started, and leaves the system's error as the last one for the caller. `code` is that
// error, or 0 when the last one still is.
report_launch_failure :: (program: string, code: u32) {
    if !code code = Windows_Api.GetLastError();

    // The system's text ends in a line break of its own.
    reason := System.get_error_string(code);

    while reason.count && (reason[reason.count - 1] == #char "\n" || reason[reason.count - 1] == #char "\r") reason.count -= 1;

    message := tprint("cannot run %: %\n", program, reason);

    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    Windows_Api.SetLastError(xx code);
}
