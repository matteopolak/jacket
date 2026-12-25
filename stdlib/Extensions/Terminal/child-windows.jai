// The Windows side of the sessions: the child runs on a pseudoconsole, which turns what it does to its console into the
// escape sequences a terminal emulator reads, and reads keys as the bytes a terminal sends.

#scope_module

open_windows_child :: (shell: string, command: string, cols: int, rows: int, directory: string) -> Child, bool {
    result: Child;

    if cols < 1 || rows < 1 || cols > 32767 || rows > 32767 || !shell.count return result, false;

    line := command_line(shell, command);

    defer free(line);
    if !line return result, false;

    // The console reads what we write to `input_write` and writes what it draws to `output_read`. A large buffer lets the
    // child's last output wait in the pipe while the console is being closed.
    input_read, input_write, output_read, output_write: W.HANDLE;

    if W.CreatePipe(*input_read, *input_write, null, 1 << 16) == .FALSE return result, false;

    if W.CreatePipe(*output_read, *output_write, null, 1 << 20) == .FALSE {
        W.CloseHandle(input_read);
        W.CloseHandle(input_write);
        return result, false;
    }

    console: W.HPCON;
    created := W.CreatePseudoConsole(.{ cast(s16) cols, cast(s16) rows }, input_read, output_write, 0, *console);

    // The console holds its own copies of the ends it uses.
    W.CloseHandle(input_read);
    W.CloseHandle(output_write);

    if created < 0 {
        W.CloseHandle(input_write);
        W.CloseHandle(output_read);
        return result, false;
    }

    process, started := start_on_console(console, line, directory);

    if !started {
        W.ClosePseudoConsole(console);
        W.CloseHandle(input_write);
        W.CloseHandle(output_read);
        return result, false;
    }

    result.windows = .{ console, input_write, output_read, process };

    return result, true;
}

read_windows_session :: (child: *Child, buffer: [] u8) -> int {
    handles := *child.windows;

    if !handles.output return -1;

    available: u32;

    if W.PeekNamedPipe(handles.output, null, 0, null, *available, null) == .FALSE return -1;

    if available == 0 {
        if !windows_poll_exit(child) return 0;

        // The child is gone and nothing is waiting. Closing the console makes it flush its last output and then end the
        // pipe. Both take a moment, so the end is when the pipe is broken, not when it is empty.
        if handles.console {
            W.ClosePseudoConsole(handles.console);
            handles.console = null;
        }

        if W.PeekNamedPipe(handles.output, null, 0, null, *available, null) == .FALSE return -1;
        if available == 0 return 0;
    }

    want := cast(u32) min(cast(s64) available, buffer.count);
    got: u32;

    if want == 0 return 0;
    if W.ReadFile(handles.output, buffer.data, want, *got) == .FALSE return -1;

    return got;
}

write_windows_session :: (child: *Child, text: string) -> accepted: int, open: bool {
    if !child.windows.input return 0, false;

    written: u32;

    if text.count {
        count := cast(u32) min(cast(s64) text.count, 1 << 16);

        if W.WriteFile(child.windows.input, text.data, count, *written) == .FALSE return 0, false;
    }

    return written, written > 0 || !windows_poll_exit(child);
}

resize_windows_session :: (child: *Child, cols: int, rows: int) -> bool {
    if cols < 1 || rows < 1 || cols > 32767 || rows > 32767 || !child.windows.console return false;

    return W.ResizePseudoConsole(child.windows.console, .{ cast(s16) cols, cast(s16) rows }) >= 0;
}

windows_poll_exit :: (child: *Child) -> bool {
    process := child.windows.process;

    if child.exited || !process return child.exited;

    if W.WaitForSingleObject(process, 0) == W.WAIT_OBJECT_0 {
        code: u32;

        W.GetExitCodeProcess(process, *code);
        child.status = cast,force(s32) code;
        child.exited = true;
    }

    return child.exited;
}

close_windows_session :: (child: *Child) {
    handles := *child.windows;

    if handles.process {
        if !windows_poll_exit(child) {
            W.TerminateProcess(handles.process, 1);
            W.WaitForSingleObject(handles.process, 0xffffffff);
        }

        W.CloseHandle(handles.process);
    }

    // The pipes go first: a console cannot block on output nobody reads.
    if handles.input W.CloseHandle(handles.input);
    if handles.output W.CloseHandle(handles.output);
    if handles.console W.ClosePseudoConsole(handles.console);

    handles.* = .{};
}

#scope_file

W :: #import "internal/bindings/windows-api/kernel";

// The UTF-16 text of `"shell" -c command`, `"shell" /c command` for `cmd`, or `"shell"` alone, ended by a zero.
command_line :: (shell: string, command: string) -> *u16 {
    builder: String_Builder;

    defer free_buffers(*builder);

    append(*builder, "\"");
    append(*builder, shell);
    append(*builder, "\"");

    if command.count {
        name := shell;
        slash := find_index_from_right(name, #char "\\");

        if slash >= 0 name = slice(name, slash + 1, name.count - slash - 1);

        slash = find_index_from_right(name, #char "/");
        if slash >= 0 name = slice(name, slash + 1, name.count - slash - 1);

        append(*builder, ifx equal_nocase(name, "cmd") || equal_nocase(name, "cmd.exe") then " /c " else " -c ");
        append(*builder, command);
    }

    text := builder_to_string(*builder);

    defer free(text);

    return to_wide(text);
}

to_wide :: (text: string) -> *u16 {
    if text.count > 0x7fffffff return null;

    count := W.MultiByteToWideChar(65001, 8, text.data, cast(s32) text.count, null, 0);

    if count <= 0 return null;

    wide := cast(*u16) alloc((cast(s64) count + 1) * 2);

    if !wide return null;

    if W.MultiByteToWideChar(65001, 8, text.data, cast(s32) text.count, wide, count) != count {
        free(wide);
        return null;
    }

    wide[count] = 0;

    return wide;
}

start_on_console :: (console: W.HPCON, line: *u16, directory: string) -> W.HANDLE, bool {
    size: u64;

    // The first call only reports how large the attribute list must be, and fails.
    W.InitializeProcThreadAttributeList(null, 1, 0, *size);

    list := cast(W.LPPROC_THREAD_ATTRIBUTE_LIST) alloc(cast(s64) size);

    if !list return null, false;

    defer free(list);

    if W.InitializeProcThreadAttributeList(list, 1, 0, *size) == .FALSE return null, false;

    defer W.DeleteProcThreadAttributeList(list);

    if W.UpdateProcThreadAttribute(list, 0, W.PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, console, size_of(W.HPCON)) == .FALSE return null, false;

    startup: W.STARTUPINFOEXW;
    startup.StartupInfo.cb = size_of(W.STARTUPINFOEXW);
    startup.lpAttributeList = list;

    // Without this the child inherits this program's own standard handles when they are redirected, and writes to them
    // and not to the console. Handles marked invalid leave it the pseudoconsole's.
    startup.StartupInfo.dwFlags = 0x100; // STARTF_USESTDHANDLES
    startup.StartupInfo.hStdInput = W.INVALID_HANDLE_VALUE;
    startup.StartupInfo.hStdOutput = W.INVALID_HANDLE_VALUE;
    startup.StartupInfo.hStdError = W.INVALID_HANDLE_VALUE;
    info: W.PROCESS_INFORMATION;

    directory_wide: *u16;

    if directory.count directory_wide = to_wide(directory);

    defer free(directory_wide);

    if W.CreateProcessW(null, line, null, null, .FALSE, W.EXTENDED_STARTUPINFO_PRESENT | W.CREATE_UNICODE_ENVIRONMENT, null, directory_wide, *startup.StartupInfo, *info) == .FALSE {
        if W.GetLastError() == 267 Windows_Text.log_refused_working_folder(directory); // ERROR_DIRECTORY
        return null, false;
    }

    W.CloseHandle(info.hThread);

    return info.hProcess, true;
}

#import "Basic";
#import "String";
Windows_Text :: #import "internal/files/windows-text";
