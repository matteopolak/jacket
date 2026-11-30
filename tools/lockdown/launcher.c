// Runs one binary as the account that owns a locked folder, inside a sandbox (macOS and Linux).
//
// `lockdown.py` builds one per allowed binary and installs it set-user-ID (mode 4711), owned by that
// account, so whoever runs it gets the binary running as the owner, which alone can read the folder
// (mode 700). A sandboxed process cannot start a set-user-ID program, so a caller passes the
// paths its sandbox would allow instead, and this program applies the sandbox itself:
//
//   launcher [--read=PATH]... [--write=PATH]... [--loopback] -- BINARY-ARGUMENTS...
//   launcher BINARY-ARGUMENTS...          (no extra paths: reads the system and the folder only)
//
// The sandbox denies the network (loopback stays with --loopback), allows reads of the system, the
// locked folder and the paths given, and writes only to the --write paths, none of which may overlap
// the folder. macOS uses Seatbelt (`sandbox-exec`), Linux bubblewrap (`bwrap`).
//
// Build-time definitions: FOLDER (the locked folder's real path) and BINARY (the binary's real path).

#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#if !defined(FOLDER) || !defined(BINARY)
#error "build with -DFOLDER='\"/locked/folder\"' -DBINARY='\"/locked/folder/bin/tool\"'"
#endif

#define MAX_PATHS 256

#if defined(__APPLE__)
static const char *SYSTEM_READS[] = {
    "/System", "/usr", "/bin", "/sbin", "/Library/Developer", "/Library/Apple", "/Library/Preferences",
    "/private/etc", "/private/var/db/dyld", "/private/var/db/timezone", "/private/var/select", "/dev",
};
#elif defined(__linux__)
static const char *SYSTEM_READS[] = {"/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc"};
#else
#error "the launcher supports macOS and Linux"
#endif

static char reads[MAX_PATHS][PATH_MAX], writes[MAX_PATHS][PATH_MAX];
static int read_count, write_count, loopback;

static void fail(const char *message, const char *detail) {
    fprintf(stderr, "launcher: %s%s%s\n", message, detail ? ": " : "", detail ? detail : "");
    exit(70);
}

// True when `path` is `root` or lies under it.
static int within(const char *path, const char *root) {
    size_t n = strlen(root);
    if (strcmp(root, "/") == 0) return 1;
    return strncmp(path, root, n) == 0 && (path[n] == '\0' || path[n] == '/');
}

// Reads the options before `--`; returns the index of the binary's first argument.
static int parse_options(int argc, char **argv) {
    int has_options = argc > 1 && (strncmp(argv[1], "--read=", 7) == 0 || strncmp(argv[1], "--write=", 8) == 0 ||
                                   strcmp(argv[1], "--loopback") == 0 || strcmp(argv[1], "--") == 0);
    if (!has_options) return 1;
    int i = 1;
    for (; i < argc && strcmp(argv[i], "--") != 0; i++) {
        const char *arg = argv[i];
        if (strcmp(arg, "--loopback") == 0) { loopback = 1; continue; }
        int is_read = strncmp(arg, "--read=", 7) == 0, is_write = strncmp(arg, "--write=", 8) == 0;
        if (!is_read && !is_write) fail("unknown option (end the options with --)", arg);
        const char *path = arg + (is_read ? 7 : 8);
        if ((is_read ? read_count : write_count) == MAX_PATHS) fail("too many paths", path);
        char *slot = is_read ? reads[read_count] : writes[write_count];
        // A read path that does not exist is left out; a write path must exist.
        if (!realpath(path, slot)) {
            if (is_write) fail("cannot resolve the write path", path);
            continue;
        }
        if (is_read) read_count++; else write_count++;
    }
    if (i == argc) fail("missing -- before the binary's arguments", NULL);
    return i + 1;
}

#if defined(__APPLE__)
// Appends `text` to the profile, failing when it no longer fits.
static void append(char **cursor, char *end, const char *text) {
    size_t n = strlen(text);
    if ((size_t)(end - *cursor) <= n) fail("sandbox profile too long", NULL);
    memcpy(*cursor, text, n + 1);
    *cursor += n;
}

// Appends `text` quoted for the profile language; with `regex`, also escaped as a literal regex.
static void append_quoted(char **cursor, char *end, const char *text, int regex) {
    for (const char *c = text; *c; c++) {
        char one[4] = {0};
        int n = 0;
        if (regex && strchr(".^$|()[]{}*+?", *c)) one[n++] = '\\';
        if (*c == '"' || *c == '\\') one[n++] = '\\';
        one[n] = *c;
        append(cursor, end, one);
    }
}

static void append_subpath(char **cursor, char *end, const char *path) {
    append(cursor, end, " (subpath \"");
    append_quoted(cursor, end, path, 0);
    append(cursor, end, "\")");
}

// xcrun caches its tool lookups in the per-user temporary folder of the account it runs as.
static void append_xcrun_cache(char **cursor, char *end, const char *temp) {
    if (!temp[0]) return;
    append(cursor, end, " (regex #\"^");
    append_quoted(cursor, end, temp, 1);
    append(cursor, end, "/xcrun_db\")");
}

static void run(int argc, char **argv, int first) {
    char user_temp[PATH_MAX] = {0}, real_temp[PATH_MAX] = {0};
    if (confstr(_CS_DARWIN_USER_TEMP_DIR, user_temp, sizeof user_temp) > 0 && !realpath(user_temp, real_temp))
        real_temp[0] = '\0';

    static char profile[1 << 20];
    char *cursor = profile, *end = profile + sizeof profile;
    append(&cursor, end, "(version 1)\n(allow default)\n(deny network*)\n");
    if (loopback) append(&cursor, end, "(allow network* (local ip \"localhost:*\") (remote ip \"localhost:*\"))\n");
    append(&cursor, end, "(deny file-read-data)\n(allow file-read-data (literal \"/\")");
    for (size_t i = 0; i < sizeof SYSTEM_READS / sizeof *SYSTEM_READS; i++) append_subpath(&cursor, end, SYSTEM_READS[i]);
    append_subpath(&cursor, end, FOLDER);
    for (int i = 0; i < read_count; i++) append_subpath(&cursor, end, reads[i]);
    for (int i = 0; i < write_count; i++) append_subpath(&cursor, end, writes[i]);
    append_xcrun_cache(&cursor, end, real_temp);
    append(&cursor, end, ")\n(deny file-write*)\n"
                         "(allow file-write* (literal \"/dev/null\") (regex #\"^/dev/tty\") (regex #\"^/dev/fd/\")");
    for (int i = 0; i < write_count; i++) append_subpath(&cursor, end, writes[i]);
    append_xcrun_cache(&cursor, end, real_temp);
    append(&cursor, end, ")\n");

    char **command = calloc((size_t)(argc - first) + 5, sizeof *command);
    if (!command) fail("out of memory", NULL);
    int n = 0;
    command[n++] = "/usr/bin/sandbox-exec";
    command[n++] = "-p";
    command[n++] = profile;
    command[n++] = BINARY;
    for (int i = first; i < argc; i++) command[n++] = argv[i];
    execv(command[0], command);
    fail("cannot start sandbox-exec", strerror(errno));
}
#else
static void run(int argc, char **argv, int first) {
    static char cwd[PATH_MAX];
    if (!getcwd(cwd, sizeof cwd)) fail("cannot read the working folder", strerror(errno));
    size_t size = (size_t)(argc - first) + 3 * (sizeof SYSTEM_READS / sizeof *SYSTEM_READS + read_count + write_count) + 24;
    char **command = calloc(size, sizeof *command);
    if (!command) fail("out of memory", NULL);
    int n = 0;
    command[n++] = "/usr/bin/bwrap";
    if (!loopback) command[n++] = "--unshare-net";
    command[n++] = "--die-with-parent";
    command[n++] = "--dev"; command[n++] = "/dev";
    command[n++] = "--proc"; command[n++] = "/proc";
    command[n++] = "--tmpfs"; command[n++] = "/tmp";
    for (size_t i = 0; i < sizeof SYSTEM_READS / sizeof *SYSTEM_READS; i++) {
        command[n++] = "--ro-bind-try"; command[n++] = (char *)SYSTEM_READS[i]; command[n++] = (char *)SYSTEM_READS[i];
    }
    command[n++] = "--ro-bind"; command[n++] = FOLDER; command[n++] = FOLDER;
    for (int i = 0; i < read_count; i++) { command[n++] = "--ro-bind"; command[n++] = reads[i]; command[n++] = reads[i]; }
    for (int i = 0; i < write_count; i++) { command[n++] = "--bind"; command[n++] = writes[i]; command[n++] = writes[i]; }
    command[n++] = "--chdir"; command[n++] = cwd;
    command[n++] = "--";
    command[n++] = BINARY;
    for (int i = first; i < argc; i++) command[n++] = argv[i];
    execv(command[0], command);
    fail("cannot start /usr/bin/bwrap", strerror(errno));
}
#endif

int main(int argc, char **argv) {
    uid_t caller = getuid(), owner = geteuid();

    // Paths are resolved with the caller's rights, so a path only the caller can open is still named
    // correctly; the binary then reads it only if its owner may.
    if (seteuid(caller) != 0) fail("cannot switch to the caller", strerror(errno));
    int first = parse_options(argc, argv);
    if (seteuid(owner) != 0) fail("cannot switch back to the folder's owner", strerror(errno));
    // Run as the owner entirely, so nothing can switch back and `access()` (which checks the real ID)
    // answers for the owner. For an ordinary account `setuid` changes only the effective ID.
    if (setreuid(owner, owner) != 0) fail("cannot become the folder's owner", strerror(errno));
    if (getuid() != owner || geteuid() != owner) fail("still running as the caller", NULL);

    for (int i = 0; i < write_count; i++) {
        if (within(writes[i], FOLDER) || within(FOLDER, writes[i]))
            fail("a write path overlaps the locked folder", writes[i]);
        if (access(writes[i], W_OK | X_OK) != 0)
            fail("the folder's account cannot write here; use a folder every user can open, such as one under /tmp",
                 writes[i]);
    }

    run(argc, argv, first);
    return 70;
}
