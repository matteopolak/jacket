// The Windows counterpart of `launcher.c`: runs the binaries of one locked folder as the account that
// owns it, inside an AppContainer. One broker serves one account.
//
// `lockdown.py` installs it as a service whose identity is the virtual account `NT SERVICE\lockdown-NAME`.
// That account alone (with SYSTEM) can read the locked folder. A launcher (`launcher_win.c`) sends the
// broker one request over the pipe `\\.\pipe\lockdown-NAME`, which only the user who locked the folder
// can open, and relays the binary's output and exit code back.
//
//   broker.exe --service ACCOUNT CONFIG       run as a service
//   broker.exe --console ACCOUNT CONFIG       run in a console as the current user (tests)
//
// CONFIG is a UTF-8 file of `key=value` lines:
//   user=SID               who may use the pipe
//   folder=PATH            the locked folder (a write path may not overlap it)
//   container=NAME         AppContainer for runs without the network; `container.loopback=NAME` with loopback
//   grants=PATH            where the paths granted to the containers are listed (for `unlock`)
//   binary=NAME<TAB>PATH   a binary a launcher may ask for
//
// A request names a binary, its arguments and environment, a working folder, and the read and write
// paths. Every file operation on those paths happens while impersonating the caller, so the broker
// does nothing the caller could not: a path is granted to the account and the container only when
// the caller may change its permissions. The binary runs in a job (killed when the launcher goes
// away) with no capabilities, so no network, and the standard input is empty.
//
// Request records: a tag byte then a NUL-terminated UTF-16 string. N name, C working folder, R read path,
// W write path, E `NAME=value`, A argument, L loopback, Z end. Reply frames: a tag byte, a 32-bit length,
// the data. o and e carry output, x the exit code, f a message that ends the run in failure.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <aclapi.h>
#include <sddl.h>
#include <userenv.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <stdarg.h>

#define MAX_BINARIES 512
#define MAX_PATHS 256
#define FRAME_DATA 32768
#define REQUEST_LIMIT (4u << 20)

typedef struct { wchar_t *name, *path; } Binary;

static struct {
    wchar_t account[64];
    wchar_t *user, *folder, *grants;
    wchar_t *container[2];            // without and with loopback
    PSID container_sid[2];
    PSID self;                        // the identity the binaries run as
    Binary binaries[MAX_BINARIES];
    int binary_count;
    int console;                      // running in a console: the caller is the account
    HANDLE stop;
    CRITICAL_SECTION grants_lock;
} broker;

static void log_line(const wchar_t *format, ...) {
    va_list args;
    va_start(args, format);
    if (broker.console) { vfwprintf(stderr, format, args); fputwc(L'\n', stderr); }
    va_end(args);
}

static wchar_t *utf8_to_wide(const char *text, int length) {
    int n = MultiByteToWideChar(CP_UTF8, 0, text, length, NULL, 0);
    wchar_t *out = calloc((size_t)n + 1, sizeof *out);
    MultiByteToWideChar(CP_UTF8, 0, text, length, out, n);
    return out;
}

static char *wide_to_utf8(const wchar_t *text) {
    int n = WideCharToMultiByte(CP_UTF8, 0, text, -1, NULL, 0, NULL, NULL);
    char *out = calloc((size_t)n + 1, 1);
    WideCharToMultiByte(CP_UTF8, 0, text, -1, out, n, NULL, NULL);
    return out;
}

// ------------------------------------------------------------------------------------------- config

static int load_config(const wchar_t *path) {
    HANDLE file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE) return 0;
    DWORD size = GetFileSize(file, NULL), got = 0;
    char *text = calloc(size + 1, 1);
    if (!ReadFile(file, text, size, &got, NULL)) { CloseHandle(file); return 0; }
    CloseHandle(file);
    for (char *line = strtok(text, "\r\n"); line; line = strtok(NULL, "\r\n")) {
        char *equals = strchr(line, '=');
        if (!equals) continue;
        *equals = 0;
        const char *key = line, *value = equals + 1;
        wchar_t *wide = utf8_to_wide(value, -1);
        if (!strcmp(key, "user")) broker.user = wide;
        else if (!strcmp(key, "folder")) broker.folder = wide;
        else if (!strcmp(key, "grants")) broker.grants = wide;
        else if (!strcmp(key, "container")) broker.container[0] = wide;
        else if (!strcmp(key, "container.loopback")) broker.container[1] = wide;
        else if (!strcmp(key, "binary") && broker.binary_count < MAX_BINARIES) {
            wchar_t *tab = wcschr(wide, L'\t');
            if (!tab) continue;
            *tab = 0;
            broker.binaries[broker.binary_count].name = wide;
            broker.binaries[broker.binary_count++].path = tab + 1;
        }
    }
    return broker.user && broker.folder && broker.container[0] && broker.container[1];
}

// ------------------------------------------------------------------------------------- permissions

// The user of the calling thread's token (the caller while impersonating, else this process).
static PSID current_user_sid(void) {
    HANDLE token;
    if (!OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, TRUE, &token) &&
        !OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return NULL;
    DWORD n = 0;
    GetTokenInformation(token, TokenUser, NULL, 0, &n);
    TOKEN_USER *user = malloc(n);
    PSID copy = NULL;
    if (GetTokenInformation(token, TokenUser, user, n, &n)) {
        copy = malloc(GetLengthSid(user->User.Sid));
        CopySid(GetLengthSid(user->User.Sid), copy, user->User.Sid);
    }
    free(user);
    CloseHandle(token);
    return copy;
}

// The container for the account, made on first use. Its SID derives from the name alone, which is
// what `lockdown.py` put in the locked folder's permissions.
static PSID container_sid(const wchar_t *name) {
    PSID sid = NULL;
    HRESULT result = CreateAppContainerProfile(name, L"Locked folder", L"Runs the binaries of a locked folder",
                                               NULL, 0, &sid);
    if (result == HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS))
        result = DeriveAppContainerSidFromAppContainerName(name, &sid);
    return FAILED(result) ? NULL : sid;
}

static int same_or_inside(const wchar_t *path, const wchar_t *root) {
    size_t n = wcslen(root);
    while (n > 0 && root[n - 1] == L'\\') n--;
    return _wcsnicmp(path, root, n) == 0 && (path[n] == 0 || path[n] == L'\\' || path[n - 1] == L'\\');
}

// Opens `path` as the caller and returns its final path (links resolved, `\\?\` removed), or NULL.
static wchar_t *resolve(const wchar_t *path, DWORD access) {
    HANDLE file = CreateFileW(path, access, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                              OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (file == INVALID_HANDLE_VALUE) return NULL;
    wchar_t *buffer = calloc(32768, sizeof *buffer);
    DWORD n = GetFinalPathNameByHandleW(file, buffer, 32767, VOLUME_NAME_DOS);
    CloseHandle(file);
    if (n == 0 || n >= 32767) { free(buffer); return NULL; }
    if (!wcsncmp(buffer, L"\\\\?\\UNC\\", 8)) { buffer[6] = L'\\'; memmove(buffer + 7, buffer + 8, (wcslen(buffer + 8) + 1) * sizeof *buffer); }
    else if (!wcsncmp(buffer, L"\\\\?\\", 4)) memmove(buffer, buffer + 4, (wcslen(buffer + 4) + 1) * sizeof *buffer);
    return buffer;
}

// Adds an allow entry for each SID to `path` unless it has the rights already. Run as the caller.
// Returns an error code (0 on success).
static DWORD grant(const wchar_t *path, PSID *sids, int count, DWORD mask) {
    PACL dacl = NULL;
    PSECURITY_DESCRIPTOR descriptor = NULL;
    DWORD error = GetNamedSecurityInfoW(path, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, NULL, NULL, &dacl, NULL, &descriptor);
    if (error) return error;
    EXPLICIT_ACCESSW entries[4];
    int needed = 0;
    for (int i = 0; i < count; i++) {
        TRUSTEEW trustee;
        BuildTrusteeWithSidW(&trustee, sids[i]);
        ACCESS_MASK have = 0;
        if (GetEffectiveRightsFromAclW(dacl, &trustee, &have) == ERROR_SUCCESS && (have & mask) == mask) continue;
        entries[needed].grfAccessPermissions = mask;
        entries[needed].grfAccessMode = GRANT_ACCESS;
        // A folder's entry is inherited by what is inside it, now and later; a file has nothing to inherit it.
        DWORD attributes = GetFileAttributesW(path);
        entries[needed].grfInheritance = attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY)
                                             ? SUB_CONTAINERS_AND_OBJECTS_INHERIT : NO_INHERITANCE;
        BuildTrusteeWithSidW(&entries[needed].Trustee, sids[i]);
        needed++;
    }
    if (needed) {
        PACL updated = NULL;
        error = SetEntriesInAclW((ULONG)needed, entries, dacl, &updated);
        if (!error) {
            error = SetNamedSecurityInfoW((LPWSTR)path, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, NULL, NULL, updated, NULL);
            LocalFree(updated);
        }
    }
    LocalFree(descriptor);
    return error;
}

static void remember_grant(const wchar_t *path) {
    if (!broker.grants) return;
    EnterCriticalSection(&broker.grants_lock);
    HANDLE file = CreateFileW(broker.grants, FILE_APPEND_DATA, FILE_SHARE_READ, NULL, OPEN_ALWAYS, 0, NULL);
    if (file != INVALID_HANDLE_VALUE) {
        char *text = wide_to_utf8(path);
        DWORD n;
        WriteFile(file, text, (DWORD)strlen(text), &n, NULL);
        WriteFile(file, "\r\n", 2, &n, NULL);
        free(text);
        CloseHandle(file);
    }
    LeaveCriticalSection(&broker.grants_lock);
}

// ------------------------------------------------------------------------------------------ request

typedef struct {
    wchar_t *name, *cwd;
    wchar_t *reads[MAX_PATHS], *writes[MAX_PATHS], *args[1024];
    int read_count, write_count, arg_count, loopback;
    wchar_t *environment;             // the double-NUL-terminated block
} Request;

static int parse_request(const BYTE *data, size_t size, Request *r) {
    size_t at = 0, env_size = 0, env_used = 0;
    r->environment = NULL;
    while (at < size) {
        char tag = (char)data[at++];
        if (tag == 'Z') { if (r->environment) r->environment[env_used] = 0; else { r->environment = calloc(2, sizeof(wchar_t)); } return r->name != NULL; }
        if (tag == 'L') { r->loopback = 1; continue; }
        const wchar_t *text = (const wchar_t *)(data + at);
        size_t length = 0;
        while (at + (length + 1) * 2 <= size && text[length]) length++;
        if (at + (length + 1) * 2 > size) return 0;
        at += (length + 1) * 2;
        wchar_t *copy = _wcsdup(text);
        if (tag == 'N') r->name = copy;
        else if (tag == 'C') r->cwd = copy;
        else if (tag == 'R' && r->read_count < MAX_PATHS) r->reads[r->read_count++] = copy;
        else if (tag == 'W' && r->write_count < MAX_PATHS) r->writes[r->write_count++] = copy;
        else if (tag == 'A' && r->arg_count < 1024) r->args[r->arg_count++] = copy;
        else if (tag == 'E') {
            if (env_used + length + 2 > env_size) { env_size = (env_used + length + 2) * 2; r->environment = realloc(r->environment, env_size * sizeof(wchar_t)); }
            memcpy(r->environment + env_used, text, (length + 1) * sizeof(wchar_t));
            env_used += length + 1;
            free(copy);
        } else return 0;
    }
    return 0;
}

// Appends `argument` to a command line quoted the way `CommandLineToArgvW` reads it back.
static void append_argument(wchar_t **line, size_t *used, size_t *capacity, const wchar_t *argument) {
    size_t need = *used + wcslen(argument) * 2 + 4;
    if (need > *capacity) { *capacity = need * 2; *line = realloc(*line, *capacity * sizeof(wchar_t)); }
    wchar_t *out = *line + *used;
    if (*used) *out++ = L' ';
    // Plain words stay as they are: `cmd /c` reads its own quotes and a quoted `/c` would break it.
    if (*argument && !wcspbrk(argument, L" \t\n\v\"")) {
        wcscpy(out, argument);
        *used = (size_t)(out + wcslen(argument) - *line);
        return;
    }
    *out++ = L'"';
    for (const wchar_t *c = argument;; c++) {
        size_t slashes = 0;
        while (*c == L'\\') { slashes++; c++; }
        if (!*c) { for (size_t i = 0; i < slashes * 2; i++) *out++ = L'\\'; break; }
        if (*c == L'"') { for (size_t i = 0; i < slashes * 2 + 1; i++) *out++ = L'\\'; *out++ = L'"'; }
        else { for (size_t i = 0; i < slashes; i++) *out++ = L'\\'; *out++ = *c; }
    }
    *out++ = L'"';
    *out = 0;
    *used = (size_t)(out - *line);
}

// ------------------------------------------------------------------------------------------ session

typedef struct {
    HANDLE pipe;
    HANDLE write_event;
    CRITICAL_SECTION write_lock;
    HANDLE job;
} Session;

static int send_frame(Session *s, char tag, const void *data, DWORD length) {
    BYTE *frame = malloc(5 + (size_t)length);
    frame[0] = (BYTE)tag;
    memcpy(frame + 1, &length, 4);
    if (length) memcpy(frame + 5, data, length);
    EnterCriticalSection(&s->write_lock);
    OVERLAPPED overlapped = {0};
    overlapped.hEvent = s->write_event;
    DWORD done = 0;
    BOOL ok = WriteFile(s->pipe, frame, 5 + length, &done, &overlapped);
    if (!ok && GetLastError() == ERROR_IO_PENDING) ok = GetOverlappedResult(s->pipe, &overlapped, &done, TRUE);
    LeaveCriticalSection(&s->write_lock);
    free(frame);
    if (!ok && s->job) TerminateJobObject(s->job, 1);
    return ok;
}

static void fail(Session *s, const char *format, ...) {
    char message[1024];
    va_list args;
    va_start(args, format);
    vsnprintf(message, sizeof message, format, args);
    va_end(args);
    send_frame(s, 'f', message, (DWORD)strlen(message));
}

typedef struct { Session *session; HANDLE source; char tag; } Relay;

static DWORD WINAPI relay_output(void *argument) {
    Relay *relay = argument;
    char buffer[FRAME_DATA];
    DWORD n;
    while (ReadFile(relay->source, buffer, sizeof buffer, &n, NULL) && n) send_frame(relay->session, relay->tag, buffer, n);
    return 0;
}

// Ends the run when the launcher goes away: its pipe end closes, so the one-byte read fails.
static DWORD WINAPI watch_client(void *argument) {
    Session *s = argument;
    HANDLE event = CreateEventW(NULL, TRUE, FALSE, NULL);
    OVERLAPPED overlapped = {0};
    overlapped.hEvent = event;
    char byte;
    DWORD n;
    if (!ReadFile(s->pipe, &byte, 1, &n, &overlapped) && GetLastError() == ERROR_IO_PENDING)
        GetOverlappedResult(s->pipe, &overlapped, &n, TRUE);
    if (s->job) TerminateJobObject(s->job, 1);
    CloseHandle(event);
    return 0;
}

static int binary_path(const wchar_t *name, const wchar_t **path) {
    for (int i = 0; i < broker.binary_count; i++)
        if (!_wcsicmp(broker.binaries[i].name, name)) { *path = broker.binaries[i].path; return 1; }
    return 0;
}

// Resolves and grants every path of `r` as the caller. On failure, writes the reason to `why`.
static int prepare_paths(Request *r, wchar_t **cwd, wchar_t *why, size_t why_size, const int loopback) {
    PSID both[2] = {broker.self, broker.container_sid[loopback]};
    for (int i = 0; i < r->read_count; i++) {
        wchar_t *real = resolve(r->reads[i], FILE_READ_ATTRIBUTES | READ_CONTROL);
        if (!real) continue;  // a read path that does not exist is left out
        // Failing is fine: a folder everyone already reads (Program Files) is read through ALL APPLICATION PACKAGES.
        if (grant(real, both, 2, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE) == 0) remember_grant(real);
        free(real);
    }
    for (int i = 0; i < r->write_count; i++) {
        wchar_t *real = resolve(r->writes[i], FILE_READ_ATTRIBUTES | READ_CONTROL | WRITE_DAC);
        if (!real) { swprintf(why, why_size, L"cannot open the write path %ls", r->writes[i]); return 0; }
        if (same_or_inside(real, broker.folder) || same_or_inside(broker.folder, real)) {
            swprintf(why, why_size, L"a write path overlaps the locked folder: %ls", real);
            free(real);
            return 0;
        }
        // The caller keeps full control, so it can remove what the binary makes there.
        PSID caller = current_user_sid();
        PSID with_user[3] = {broker.self, broker.container_sid[loopback], caller};
        DWORD error = grant(real, with_user, caller ? 3 : 2, FILE_ALL_ACCESS);
        free(caller);
        if (error) { swprintf(why, why_size, L"cannot let the binary write to %ls (error %lu)", real, error); free(real); return 0; }
        remember_grant(real);
        free(real);
    }
    if (r->cwd && *r->cwd) {
        *cwd = resolve(r->cwd, FILE_READ_ATTRIBUTES);
        if (!*cwd) { swprintf(why, why_size, L"cannot open the working folder %ls", r->cwd); return 0; }
    }
    return 1;
}

static void run_request(Session *s, Request *r) {
    const wchar_t *path;
    wchar_t why[1024] = L"";
    if (!binary_path(r->name, &path)) { fail(s, "no binary named that is locked here"); return; }
    int lo = r->loopback ? 1 : 0;

    wchar_t *cwd = NULL;
    if (!broker.console && !ImpersonateNamedPipeClient(s->pipe)) { fail(s, "cannot act as the caller"); return; }
    int ok = prepare_paths(r, &cwd, why, 1024, lo);
    if (!broker.console) RevertToSelf();
    if (!ok) { char *text = wide_to_utf8(why); fail(s, "%s", text); free(text); return; }

    SECURITY_ATTRIBUTES inherit = {sizeof inherit, NULL, TRUE};
    HANDLE out_read, out_write, err_read, err_write, input;
    if (!CreatePipe(&out_read, &out_write, &inherit, 0) || !CreatePipe(&err_read, &err_write, &inherit, 0)) { fail(s, "cannot make pipes"); return; }
    SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(err_read, HANDLE_FLAG_INHERIT, 0);
    input = CreateFileW(L"NUL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, &inherit, OPEN_EXISTING, 0, NULL);

    wchar_t *line = NULL;
    size_t used = 0, capacity = 0;
    append_argument(&line, &used, &capacity, path);
    for (int i = 0; i < r->arg_count; i++) append_argument(&line, &used, &capacity, r->args[i]);

    HANDLE handles[3] = {input, out_write, err_write};
    SECURITY_CAPABILITIES capabilities = {broker.container_sid[lo], NULL, 0, 0};
    STARTUPINFOEXW startup = {0};
    startup.StartupInfo.cb = sizeof startup;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = input;
    startup.StartupInfo.hStdOutput = out_write;
    startup.StartupInfo.hStdError = err_write;
    SIZE_T attribute_size = 0;
    InitializeProcThreadAttributeList(NULL, 2, 0, &attribute_size);
    startup.lpAttributeList = malloc(attribute_size);
    InitializeProcThreadAttributeList(startup.lpAttributeList, 2, 0, &attribute_size);
    UpdateProcThreadAttribute(startup.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles, sizeof handles, NULL, NULL);
    UpdateProcThreadAttribute(startup.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities, sizeof capabilities, NULL, NULL);

    s->job = CreateJobObjectW(NULL, NULL);
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits = {0};
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    SetInformationJobObject(s->job, JobObjectExtendedLimitInformation, &limits, sizeof limits);

    PROCESS_INFORMATION process = {0};
    BOOL created = CreateProcessW(path, line, NULL, NULL, TRUE,
                                  CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                                  r->environment, cwd, &startup.StartupInfo, &process);
    DWORD error = GetLastError();
    DeleteProcThreadAttributeList(startup.lpAttributeList);
    free(startup.lpAttributeList);
    CloseHandle(out_write);
    CloseHandle(err_write);
    CloseHandle(input);
    free(line);
    free(cwd);
    if (!created) {
        fail(s, "cannot start the binary (error %lu)", error);
    } else {
        AssignProcessToJobObject(s->job, process.hProcess);
        HANDLE watcher = CreateThread(NULL, 0, watch_client, s, 0, NULL);
        Relay out = {s, out_read, 'o'}, err = {s, err_read, 'e'};
        HANDLE relays[2] = {CreateThread(NULL, 0, relay_output, &out, 0, NULL), CreateThread(NULL, 0, relay_output, &err, 0, NULL)};
        ResumeThread(process.hThread);
        WaitForSingleObject(process.hProcess, INFINITE);
        DWORD code = 1;
        GetExitCodeProcess(process.hProcess, &code);
        TerminateJobObject(s->job, code);  // anything left behind holds the pipes open
        WaitForMultipleObjects(2, relays, TRUE, INFINITE);
        send_frame(s, 'x', &code, 4);
        CloseHandle(relays[0]);
        CloseHandle(relays[1]);
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
        // The watcher's read ends when cancelled; it may not have started yet, so cancel until it is done.
        while (WaitForSingleObject(watcher, 20) == WAIT_TIMEOUT) CancelIoEx(s->pipe, NULL);
        CloseHandle(watcher);
    }
    CloseHandle(out_read);
    CloseHandle(err_read);
    CloseHandle(s->job);
    s->job = NULL;
}

static DWORD WINAPI serve_client(void *argument) {
    Session session = {0};
    session.pipe = argument;
    session.write_event = CreateEventW(NULL, FALSE, FALSE, NULL);
    InitializeCriticalSection(&session.write_lock);

    BYTE *data = NULL;
    size_t size = 0;
    BYTE chunk[65536];
    OVERLAPPED overlapped = {0};
    overlapped.hEvent = CreateEventW(NULL, FALSE, FALSE, NULL);
    for (;;) {
        DWORD n = 0;
        BOOL ok = ReadFile(session.pipe, chunk, sizeof chunk, &n, &overlapped);
        DWORD error = ok ? 0 : GetLastError();
        if (!ok && error == ERROR_IO_PENDING) { ok = GetOverlappedResult(session.pipe, &overlapped, &n, TRUE); error = ok ? 0 : GetLastError(); }
        if (!ok && error != ERROR_MORE_DATA) break;
        if (size + n > REQUEST_LIMIT) { size = 0; break; }
        data = realloc(data, size + n);
        memcpy(data + size, chunk, n);
        size += n;
        if (ok) break;
    }
    CloseHandle(overlapped.hEvent);
    Request request = {0};
    if (size && parse_request(data, size, &request)) run_request(&session, &request);
    else if (size) fail(&session, "malformed request");
    free(data);
    FlushFileBuffers(session.pipe);
    DisconnectNamedPipe(session.pipe);
    CloseHandle(session.pipe);
    CloseHandle(session.write_event);
    DeleteCriticalSection(&session.write_lock);
    return 0;
}

// ------------------------------------------------------------------------------------------- server

static void serve(void) {
    wchar_t name[128];
    swprintf(name, 128, L"\\\\.\\pipe\\lockdown-%ls", broker.account);
    // Only the user who locked the folder and this account may open the pipe.
    wchar_t sddl[512];
    wchar_t *self_text = NULL;
    ConvertSidToStringSidW(broker.self, &self_text);
    swprintf(sddl, 512, L"D:(A;;GA;;;%ls)(A;;GA;;;%ls)", broker.user, self_text);
    LocalFree(self_text);
    SECURITY_ATTRIBUTES attributes = {sizeof attributes, NULL, FALSE};
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, SDDL_REVISION_1, &attributes.lpSecurityDescriptor, NULL)) return;

    for (;;) {
        HANDLE pipe = CreateNamedPipeW(name, PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
                                       PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                                       PIPE_UNLIMITED_INSTANCES, 1 << 16, 1 << 16, 0, &attributes);
        if (pipe == INVALID_HANDLE_VALUE) { log_line(L"cannot create the pipe (error %lu)", GetLastError()); return; }
        OVERLAPPED overlapped = {0};
        overlapped.hEvent = CreateEventW(NULL, TRUE, FALSE, NULL);
        BOOL connected = ConnectNamedPipe(pipe, &overlapped);
        if (!connected && GetLastError() == ERROR_IO_PENDING) {
            HANDLE waits[2] = {overlapped.hEvent, broker.stop};
            if (WaitForMultipleObjects(2, waits, FALSE, INFINITE) != WAIT_OBJECT_0) { CancelIo(pipe); CloseHandle(pipe); CloseHandle(overlapped.hEvent); return; }
            connected = TRUE;
        } else if (!connected) connected = GetLastError() == ERROR_PIPE_CONNECTED;
        CloseHandle(overlapped.hEvent);
        if (!connected) { CloseHandle(pipe); continue; }
        HANDLE thread = CreateThread(NULL, 0, serve_client, pipe, 0, NULL);
        if (thread) CloseHandle(thread); else CloseHandle(pipe);
    }
}

static int start(const wchar_t *account, const wchar_t *config) {
    InitializeCriticalSection(&broker.grants_lock);
    wcsncpy(broker.account, account, 63);
    if (!load_config(config)) { log_line(L"cannot read the configuration %ls", config); return 0; }
    broker.self = current_user_sid();
    for (int i = 0; i < 2; i++) {
        broker.container_sid[i] = container_sid(broker.container[i]);
        if (!broker.container_sid[i]) { log_line(L"cannot make the AppContainer %ls", broker.container[i]); return 0; }
    }
    return broker.self != NULL;
}

static SERVICE_STATUS_HANDLE status_handle;
static wchar_t *service_config;

static void set_state(DWORD state) {
    SERVICE_STATUS status = {SERVICE_WIN32_OWN_PROCESS, state, state == SERVICE_RUNNING ? SERVICE_ACCEPT_STOP : 0, 0, 0, 0};
    SetServiceStatus(status_handle, &status);
}

static DWORD WINAPI control(DWORD code, DWORD type, void *data, void *context) {
    (void)type; (void)data; (void)context;
    if (code == SERVICE_CONTROL_STOP) { set_state(SERVICE_STOP_PENDING); SetEvent(broker.stop); }
    return NO_ERROR;
}

static void WINAPI service_main(DWORD argc, wchar_t **argv) {
    (void)argc; (void)argv;
    status_handle = RegisterServiceCtrlHandlerExW(L"", control, NULL);
    set_state(SERVICE_START_PENDING);
    broker.stop = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (start(broker.account, service_config)) { set_state(SERVICE_RUNNING); serve(); }
    set_state(SERVICE_STOPPED);
}

int wmain(int argc, wchar_t **argv) {
    if (argc != 4 || (wcscmp(argv[1], L"--service") && wcscmp(argv[1], L"--console"))) {
        fputws(L"usage: broker --service|--console ACCOUNT CONFIG\n", stderr);
        return 2;
    }
    if (!wcscmp(argv[1], L"--console")) {
        broker.console = 1;
        broker.stop = CreateEventW(NULL, TRUE, FALSE, NULL);
        if (!start(argv[2], argv[3])) return 1;
        fputws(L"ready\n", stdout);
        fflush(stdout);
        serve();
        return 0;
    }
    wcsncpy(broker.account, argv[2], 63);
    service_config = argv[3];
    SERVICE_TABLE_ENTRYW table[] = {{L"", service_main}, {NULL, NULL}};
    return StartServiceCtrlDispatcherW(table) ? 0 : 1;
}
