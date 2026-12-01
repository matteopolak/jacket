// Runs one binary of a locked folder through its broker (Windows). See `broker_win.c`.
//
// `lockdown.py` installs one copy of this program per binary as `ROOT\ACCOUNT\launchers\NAME.exe`; it
// reads which binary and which broker from its own path, so the copies are identical.
//
//   NAME.exe [--read=PATH]... [--write=PATH]... [--loopback] -- BINARY-ARGUMENTS...
//   NAME.exe BINARY-ARGUMENTS...          (no extra paths: reads the system and the folder only)
//
// Paths are made absolute here and checked again by the broker with the caller's rights. The
// binary's standard input is empty; its output and exit code come back through the pipe.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <shellapi.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_PATHS 256

static void die(const wchar_t *message, const wchar_t *detail) {
    fwprintf(stderr, L"launcher: %ls%ls%ls\n", message, detail ? L": " : L"", detail ? detail : L"");
    exit(70);
}

typedef struct { BYTE *data; size_t size, capacity; } Message;

static void append(Message *m, const void *data, size_t n) {
    if (m->size + n > m->capacity) {
        m->capacity = (m->size + n) * 2;
        m->data = realloc(m->data, m->capacity);
        if (!m->data) die(L"out of memory", NULL);
    }
    memcpy(m->data + m->size, data, n);
    m->size += n;
}

static void record(Message *m, char tag, const wchar_t *text) {
    append(m, &tag, 1);
    if (text) append(m, text, (wcslen(text) + 1) * sizeof(wchar_t));
}

static wchar_t *absolute(const wchar_t *path) {
    DWORD n = GetFullPathNameW(path, 0, NULL, NULL);
    wchar_t *full = calloc(n + 1, sizeof *full);
    if (!n || !GetFullPathNameW(path, n, full, NULL)) die(L"cannot make the path absolute", path);
    return full;
}

static int read_exact(HANDLE pipe, BYTE *buffer, DWORD size, DWORD *got) {
    return ReadFile(pipe, buffer, size, got, NULL) || GetLastError() == ERROR_MORE_DATA;
}

int wmain(int argc, wchar_t **argv) {
    wchar_t self[MAX_PATH * 2];
    DWORD n = GetModuleFileNameW(NULL, self, sizeof self / sizeof *self);
    if (!n || n >= sizeof self / sizeof *self) die(L"cannot find this program", NULL);
    // ...\ACCOUNT\launchers\NAME.exe
    wchar_t *name = wcsrchr(self, L'\\');
    if (!name) die(L"unexpected program path", self);
    *name++ = 0;
    wchar_t *launchers = wcsrchr(self, L'\\');
    if (!launchers || _wcsicmp(launchers + 1, L"launchers")) die(L"not installed by lockdown.py", NULL);
    *launchers = 0;
    wchar_t *account = wcsrchr(self, L'\\');
    if (!account) die(L"unexpected program path", self);
    account++;

    Message message = {0};
    record(&message, 'N', name);
    wchar_t cwd[MAX_PATH * 4];
    if (!GetCurrentDirectoryW(sizeof cwd / sizeof *cwd, cwd)) die(L"cannot read the working folder", NULL);
    record(&message, 'C', cwd);

    int first = 1;
    int has_options = argc > 1 && (!wcsncmp(argv[1], L"--read=", 7) || !wcsncmp(argv[1], L"--write=", 8) ||
                                   !wcscmp(argv[1], L"--loopback") || !wcscmp(argv[1], L"--"));
    if (has_options) {
        int i = 1, reads = 0, writes = 0;
        for (; i < argc && wcscmp(argv[i], L"--"); i++) {
            const wchar_t *arg = argv[i];
            if (!wcscmp(arg, L"--loopback")) { record(&message, 'L', NULL); continue; }
            int is_read = !wcsncmp(arg, L"--read=", 7), is_write = !wcsncmp(arg, L"--write=", 8);
            if (!is_read && !is_write) die(L"unknown option (end the options with --)", arg);
            if ((is_read ? reads++ : writes++) == MAX_PATHS) die(L"too many paths", arg);
            wchar_t *path = absolute(arg + (is_read ? 7 : 8));
            record(&message, is_read ? 'R' : 'W', path);
            free(path);
        }
        if (i == argc) die(L"missing -- before the binary's arguments", NULL);
        first = i + 1;
    }
    for (int i = first; i < argc; i++) record(&message, 'A', argv[i]);

    wchar_t *environment = GetEnvironmentStringsW();
    for (const wchar_t *e = environment; *e; e += wcslen(e) + 1)
        if (*e != L'=') record(&message, 'E', e);  // a leading `=` is a per-drive folder, not a variable
    FreeEnvironmentStringsW(environment);
    record(&message, 'Z', NULL);

    wchar_t pipe_name[128];
    swprintf(pipe_name, 128, L"\\\\.\\pipe\\lockdown-%ls", account);
    HANDLE pipe = INVALID_HANDLE_VALUE;
    for (int attempt = 0; attempt < 50; attempt++) {
        pipe = CreateFileW(pipe_name, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, SECURITY_SQOS_PRESENT | SECURITY_IMPERSONATION, NULL);
        if (pipe != INVALID_HANDLE_VALUE) break;
        // Busy while the broker makes its next pipe instance.
        if (GetLastError() != ERROR_PIPE_BUSY) break;
        WaitNamedPipeW(pipe_name, 100);
    }
    if (pipe == INVALID_HANDLE_VALUE) {
        wchar_t code[32];
        swprintf(code, 32, L"error %lu", GetLastError());
        die(L"cannot reach the broker (is its service running, and was the folder locked by you?)", code);
    }
    DWORD mode = PIPE_READMODE_MESSAGE;
    SetNamedPipeHandleState(pipe, &mode, NULL, NULL);
    DWORD written;
    if (!WriteFile(pipe, message.data, (DWORD)message.size, &written, NULL)) die(L"cannot send the request", NULL);

    BYTE *frame = malloc(5 + 65536);
    HANDLE streams[2] = {GetStdHandle(STD_OUTPUT_HANDLE), GetStdHandle(STD_ERROR_HANDLE)};
    for (;;) {
        DWORD got = 0;
        if (!read_exact(pipe, frame, 5 + 65536, &got) || got < 5) die(L"the broker closed the connection", NULL);
        DWORD length;
        memcpy(&length, frame + 1, 4);
        if (got != 5 + length) die(L"the broker sent a malformed frame", NULL);
        switch (frame[0]) {
        case 'o': case 'e': {
            DWORD done;
            HANDLE stream = streams[frame[0] == 'e'];
            if (stream && stream != INVALID_HANDLE_VALUE) WriteFile(stream, frame + 5, length, &done, NULL);
            break;
        }
        case 'x': {
            DWORD code;
            memcpy(&code, frame + 5, 4);
            return (int)code;
        }
        case 'f': {
            fprintf(stderr, "launcher: %.*s\n", (int)length, frame + 5);
            return 70;
        }
        default: die(L"the broker sent an unknown frame", NULL);
        }
    }
}
