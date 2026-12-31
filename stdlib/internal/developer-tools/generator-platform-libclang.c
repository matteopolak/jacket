/* The machine's libclang, which Bindings_Generator reads headers with. It is found and loaded at the first call
 * that needs it, so a program that uses the module starts without it, and every `clang_*` function it declares
 * is a jump to the loaded one. Nothing of ours stands in: without a new enough libclang the program says what to
 * install and stops.
 *
 * Where it is looked for, and every message, are those of crates/jaic-toolchain/src/libclang.rs, which jacket
 * asks before it runs the generator. Included by generator-platform-native.c. */

/* The oldest libclang the generator is tested with, LLVM's and Apple's: `MINIMUM` and `MINIMUM_APPLE` of the file
 * above. */
#define GP_MINIMUM 18
#define GP_MINIMUM_APPLE 17
#define GP_PATH 4096

#if defined(_WIN32)
#define GP_SEPARATOR "\\"
#define GP_LIBRARY "libclang.dll"
#else
#define GP_SEPARATOR "/"
#if defined(__APPLE__)
#define GP_LIBRARY "libclang.dylib"
#else
#define GP_LIBRARY "libclang.so"
#endif
#endif

/* The errors, as jaic-toolchain prints them: what is wrong, then what to do. */
static void gp_stop(const char *what, const char *note) {
    fflush(stdout);
    fprintf(stderr, "Bindings_Generator needs libclang of LLVM %d or newer\n%s\nnote: %s\n", GP_MINIMUM, what, note);
    fflush(stderr);
    exit(1);
}

#if defined(_WIN32)
/* Paths and variables are UTF-8 here, so a folder whose name the code page cannot say is still found: each call
 * into Windows converts. */
static const wchar_t *gp_wide(const char *text, wchar_t *wide) {
    if (!MultiByteToWideChar(CP_UTF8, 0, text, -1, wide, GP_PATH)) wide[0] = 0;
    return wide;
}
#endif

/* The variable `name`, or 0 when it is unset or empty. The result is never freed. */
static const char *gp_getenv(const char *name) {
#if defined(_WIN32)
    wchar_t wide[GP_PATH];
    const wchar_t *value = _wgetenv(gp_wide(name, wide));
    int length = value && *value ? WideCharToMultiByte(CP_UTF8, 0, value, -1, NULL, 0, NULL, NULL) : 0;
    char *text = length ? malloc((size_t)length) : NULL;
    if (text) WideCharToMultiByte(CP_UTF8, 0, value, -1, text, length, NULL, NULL);
    return text;
#else
    const char *value = getenv(name);
    return value && *value ? value : NULL;
#endif
}

static int gp_is_file(const char *path) {
#if defined(_WIN32)
    wchar_t wide[GP_PATH];
    DWORD attributes = GetFileAttributesW(gp_wide(path, wide));
    return attributes != INVALID_FILE_ATTRIBUTES && !(attributes & FILE_ATTRIBUTE_DIRECTORY);
#else
    struct stat status;
    return stat(path, &status) == 0 && S_ISREG(status.st_mode);
#endif
}

#if !defined(__APPLE__)
/* `name` in one of the folders of PATH, or 0. */
static int gp_on_path(const char *name, char *found, size_t capacity) {
    const char *path = gp_getenv("PATH");
#if defined(_WIN32)
    const char separator = ';';
    const char *extension = ".exe";
#else
    const char separator = ':';
    const char *extension = "";
#endif
    while (path && *path) {
        const char *end = strchr(path, separator);
        size_t length = end ? (size_t)(end - path) : strlen(path);
        if (length && (size_t)snprintf(found, capacity, "%.*s" GP_SEPARATOR "%s%s", (int)length, path, name,
                                       extension) < capacity &&
            gp_is_file(found))
            return 1;
        path = end ? end + 1 : NULL;
    }
    return 0;
}
#endif

/* How to get a new enough one here, with the package manager this machine has. */
static const char *gp_install_note(void) {
#if defined(__APPLE__)
    return "install the Xcode command line tools with `xcode-select --install`";
#else
    char tool[GP_PATH];
#if defined(__linux__)
    /* A program of the Nix package cannot load a distribution's library. */
    ssize_t length = readlink("/proc/self/exe", tool, sizeof tool - 1);
    if (length > 0 && strncmp(tool, "/nix/store/", strlen("/nix/store/")) == 0)
        return "install libclang with `nix build github:matteopolak/jacket#libclang -o ~/.jacket-libclang` and set "
               "JACKET_LIBCLANG_PREFIX=$HOME/.jacket-libclang";
#endif
#if defined(_WIN32)
    if (gp_on_path("winget", tool, sizeof tool))
        return "install libclang, LLVM 18 or newer, with `winget install LLVM.LLVM`";
#else
    if (gp_on_path("apt-get", tool, sizeof tool))
        return "install libclang, LLVM 18 or newer, with `apt install clang libclang-dev`; where that is older, "
               "take `clang-21 libclang-21-dev` from https://apt.llvm.org and set LLVM_PREFIX=/usr/lib/llvm-21";
    if (gp_on_path("dnf", tool, sizeof tool))
        return "install libclang, LLVM 18 or newer, with `dnf install clang clang-devel`";
    if (gp_on_path("pacman", tool, sizeof tool))
        return "install libclang, LLVM 18 or newer, with `pacman -S clang`";
    if (gp_on_path("brew", tool, sizeof tool))
        return "install libclang, LLVM 18 or newer, with `brew install llvm`";
#endif
    return "download LLVM from https://github.com/llvm/llvm-project/releases";
#endif
}

/* The library to load into `path`, and the folder it is in into `folder`. */
static void gp_locate(char *folder, char *path) {
    char clang[GP_PATH], what[3 * GP_PATH], note[GP_PATH];
    /* The last is for a package that depends on a libclang: it is read for nothing else. */
    const char *variables[] = {"LLVM_SYS_231_PREFIX", "LLVM_PREFIX", "JACKET_LIBCLANG_PREFIX"};

    /* An install the user named replaces the place looked in. */
    for (int i = 0; i < 3; i++) {
        const char *prefix = gp_getenv(variables[i]);
        if (!prefix) continue;
#if defined(_WIN32)
        snprintf(folder, GP_PATH, "%s\\bin", prefix);
        snprintf(clang, sizeof clang, "%s\\bin\\clang.exe", prefix);
#else
        snprintf(folder, GP_PATH, "%s/lib", prefix);
        snprintf(clang, sizeof clang, "%s/bin/clang", prefix);
#endif
        snprintf(path, GP_PATH, "%s" GP_SEPARATOR GP_LIBRARY, folder);
        if (gp_is_file(path) && gp_is_file(clang)) return;
        snprintf(what, sizeof what, "%s names `%s`, which has no " GP_LIBRARY " with a clang beside it",
                 variables[i], prefix);
        snprintf(note, sizeof note,
                 "point %s at an LLVM or Xcode toolchain's `usr` folder that has both, or unset it", variables[i]);
        gp_stop(what, note);
    }

#if defined(__APPLE__)
    /* The selected developer folder, in the order `xcode-select -p` uses (crates/jaic-toolchain/src/apple.rs). */
    char developer[GP_PATH], link[GP_PATH];
    struct stat status;
    const char *named = gp_getenv("DEVELOPER_DIR");
    ssize_t length = readlink("/var/db/xcode_select_link", link, sizeof link - 1);

    if (named) {
        snprintf(developer, sizeof developer, "%s", named);
    } else if (length > 0) {
        link[length] = 0;
        snprintf(developer, sizeof developer, "%s", link);
    } else if (stat("/Applications/Xcode.app/Contents/Developer", &status) == 0) {
        snprintf(developer, sizeof developer, "/Applications/Xcode.app/Contents/Developer");
    } else {
        snprintf(developer, sizeof developer, "/Library/Developer/CommandLineTools");
    }
    snprintf(what, sizeof what, "%s/Toolchains/XcodeDefault.xctoolchain", developer);
    if (stat(what, &status) == 0 && S_ISDIR(status.st_mode))
        snprintf(folder, GP_PATH, "%s/usr/lib", what);
    else
        snprintf(folder, GP_PATH, "%s/usr/lib", developer);
    snprintf(path, GP_PATH, "%s/" GP_LIBRARY, folder);
    if (gp_is_file(path)) return;
    snprintf(what, sizeof what, "the selected developer folder %s has no %s", developer, path);
    gp_stop(what, "select a complete Xcode with `xcode-select -s /Applications/Xcode.app/Contents/Developer`, "
                  "install the Command Line Tools with `xcode-select --install`, or set DEVELOPER_DIR");
#elif defined(_WIN32)
    const char *bases[] = {gp_getenv("ProgramFiles"), "C:\\Program Files", gp_getenv("ProgramFiles(x86)")};

    for (int i = 0; i < 3; i++) {
        if (!bases[i]) continue;
        snprintf(folder, GP_PATH, "%s\\LLVM\\bin", bases[i]);
        snprintf(path, GP_PATH, "%s\\" GP_LIBRARY, folder);
        snprintf(clang, sizeof clang, "%s\\clang.exe", folder);
        if (gp_is_file(path) && gp_is_file(clang)) return;
    }
    gp_stop("there is no libclang.dll in Program Files\\LLVM\\bin", gp_install_note());
#else
    /* The install the `clang` on PATH belongs to: `/usr/bin/clang` links into it. */
    if (!gp_on_path("clang", clang, sizeof clang)) gp_stop("there is no `clang` on PATH", gp_install_note());

    char *program = realpath(clang, NULL);
    snprintf(what, sizeof what, "%s", program ? program : clang);
    free(program);
    for (int parts = 0; parts < 2; parts++) {
        char *last = strrchr(what, '/');
        if (last) *last = 0;
    }
    const char *libraries[] = {"lib", "lib64"};

    for (int i = 0; i < 2; i++) {
        snprintf(folder, GP_PATH, "%s/%s", what, libraries[i]);
        snprintf(path, GP_PATH, "%s/" GP_LIBRARY, folder);
        if (gp_is_file(path)) return;
    }
    snprintf(what, sizeof what, "%s has no libclang.so", clang);
    gp_stop(what, gp_install_note());
#endif
}

typedef struct {
    const void *data;
    unsigned flags;
} GP_CXString;

#if defined(_WIN32)
typedef HMODULE GP_Library;
#define GP_SYMBOL(library, name) ((void (*)(void))(void *)GetProcAddress(library, name))
#else
typedef void *GP_Library;
#define GP_SYMBOL(library, name) ((void (*)(void))dlsym(library, name))
#endif

static GP_Library gp_library;
static char gp_loaded[GP_PATH];

/* Refuses a libclang older than the minimum, which it says in `Ubuntu clang version 23.1.0` and the like. */
static void gp_check_version(const char *folder) {
    GP_CXString (*version_of)(void) = (GP_CXString (*)(void))GP_SYMBOL(gp_library, "clang_getClangVersion");
    const char *(*cstring)(GP_CXString) = (const char *(*)(GP_CXString))GP_SYMBOL(gp_library, "clang_getCString");
    void (*dispose)(GP_CXString) = (void (*)(GP_CXString))GP_SYMBOL(gp_library, "clang_disposeString");
    char what[2 * GP_PATH];
    int version = 0, apple = 0;

    if (version_of && cstring && dispose) {
        GP_CXString said = version_of();
        const char *text = cstring(said);
        const char *number = text ? strstr(text, "clang version ") : NULL;
        if (number) {
            version = atoi(number + strlen("clang version "));
            apple = strncmp(text, "Apple ", 6) == 0;
        }
        dispose(said);
    }
    int minimum = apple ? GP_MINIMUM_APPLE : GP_MINIMUM;
    if (version >= minimum) return;
    if (version)
        snprintf(what, sizeof what, "libclang in %s is %s %d, and %d or newer is needed", folder,
                 apple ? "Apple clang" : "version", version, minimum);
    else
        snprintf(what, sizeof what, "%s does not say its version", folder);
#if defined(__APPLE__)
    gp_stop(what, "update Xcode (Software Update), or `brew install llvm` and set "
                  "LLVM_PREFIX=\"$(brew --prefix llvm)\"");
#elif defined(_WIN32)
    gp_stop(what, "`winget upgrade LLVM.LLVM` installs the current one");
#else
    gp_stop(what, "install a newer one (https://apt.llvm.org for Debian and Ubuntu) and set LLVM_PREFIX to its "
                  "folder, /usr/lib/llvm-<version> there");
#endif
}

static void gp_load(void) {
    char folder[GP_PATH], path[GP_PATH], what[3 * GP_PATH];

    gp_locate(folder, path);
#if defined(_WIN32)
    /* The libraries libclang.dll needs are beside it. */
    wchar_t wide[GP_PATH];
    gp_library = LoadLibraryExW(gp_wide(path, wide), NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!gp_library) {
        snprintf(what, sizeof what, "%s cannot be loaded: Windows error %lu", path, GetLastError());
        gp_stop(what, gp_install_note());
    }
#else
    gp_library = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    if (!gp_library) {
        snprintf(what, sizeof what, "%s cannot be loaded: %s", path, dlerror());
        gp_stop(what, gp_install_note());
    }
#endif
    gp_check_version(folder);
    memcpy(gp_loaded, path, sizeof gp_loaded);
}

#if defined(_WIN32)
static BOOL CALLBACK gp_load_callback(PINIT_ONCE once, PVOID parameter, PVOID *context) {
    (void)once, (void)parameter, (void)context;
    gp_load();
    return TRUE;
}
#endif

/* Threads may make their first calls together: one loads and the others wait for it. */
static void gp_load_once(void) {
#if defined(_WIN32)
    static INIT_ONCE once = INIT_ONCE_STATIC_INIT;
    InitOnceExecuteOnce(&once, gp_load_callback, NULL, NULL);
#else
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, gp_load);
#endif
}

GP_EXPORT const char *gp_libclang_path(void) {
    gp_load_once();
    return gp_loaded;
}

/* The loaded `name`, kept in `slot` for the calls after this one. Threads may make their first calls together:
 * one loads and the others wait for it. */
__attribute__((used)) static void (*gp_resolve(void (**slot)(void), const char *name))(void) {
    gp_load_once();
    void (*found)(void) = GP_SYMBOL(gp_library, name);
    if (!found) {
        char what[GP_PATH];
        snprintf(what, sizeof what, "this libclang has no %s", name);
        gp_stop(what, gp_install_note());
    }
    *slot = found;
    return found;
}

/* Where each forwarded function jumps, once it has been called. */
#define GP_CLANG(name)                                                                                              \
    __attribute__((used)) static void (*gp_to_##name)(void);                                                        \
    __attribute__((used)) static const char gp_name_##name[] = #name;
#include "generator-platform-libclang-symbols.h"
#undef GP_CLANG

/* The forwarded functions. Each is a jump, which keeps every argument where the caller put it, whatever its type,
 * so it needs no declaration of the function it forwards. The first call goes through `gp_first`, which keeps the
 * argument registers across gp_resolve (libclang takes no floating-point arguments). */
#if defined(__APPLE__)
#define GP_ASM(name) "_" #name
#else
#define GP_ASM(name) #name
#endif

#if defined(__x86_64__) && defined(_WIN32)
__asm__(".text\n.p2align 4\ngp_first:\n"
        "pushq %rcx\npushq %rdx\npushq %r8\npushq %r9\nsubq $40, %rsp\n"
        "movq %r11, %rcx\nmovq %r10, %rdx\ncallq gp_resolve\n"
        "addq $40, %rsp\npopq %r9\npopq %r8\npopq %rdx\npopq %rcx\njmpq *%rax\n");
#elif defined(__x86_64__)
__asm__(".text\n.p2align 4\ngp_first:\n"
        "pushq %rdi\npushq %rsi\npushq %rdx\npushq %rcx\npushq %r8\npushq %r9\nsubq $8, %rsp\n"
        "movq %r11, %rdi\nmovq %r10, %rsi\ncallq " GP_ASM(gp_resolve) "\n"
        "addq $8, %rsp\npopq %r9\npopq %r8\npopq %rcx\npopq %rdx\npopq %rsi\npopq %rdi\njmpq *%rax\n");
#elif defined(__aarch64__)
__asm__(".text\n.p2align 4\ngp_first:\n"
        "stp x29, x30, [sp, #-96]!\nstp x0, x1, [sp, #16]\nstp x2, x3, [sp, #32]\n"
        "stp x4, x5, [sp, #48]\nstp x6, x7, [sp, #64]\nstr x8, [sp, #80]\n"
        "mov x0, x16\nmov x1, x17\nbl " GP_ASM(gp_resolve) "\nmov x16, x0\n"
        "ldp x0, x1, [sp, #16]\nldp x2, x3, [sp, #32]\nldp x4, x5, [sp, #48]\nldp x6, x7, [sp, #64]\n"
        "ldr x8, [sp, #80]\nldp x29, x30, [sp], #96\nbr x16\n");
#else
#error "the libclang jumps are written for x86-64 and AArch64"
#endif

#if defined(__x86_64__)
#define GP_JUMP(name)                                                                                               \
    "movq " GP_ASM(gp_to_##name) "(%rip), %rax\ntestq %rax, %rax\nje 1f\njmpq *%rax\n"                              \
    "1:\nleaq " GP_ASM(gp_to_##name) "(%rip), %r11\nleaq " GP_ASM(gp_name_##name) "(%rip), %r10\njmp gp_first\n"
#elif defined(__APPLE__)
#define GP_JUMP(name)                                                                                               \
    "adrp x16, _gp_to_" #name "@PAGE\nldr x16, [x16, _gp_to_" #name "@PAGEOFF]\ncbz x16, 1f\nbr x16\n"              \
    "1:\nadrp x16, _gp_to_" #name "@PAGE\nadd x16, x16, _gp_to_" #name "@PAGEOFF\n"                                 \
    "adrp x17, _gp_name_" #name "@PAGE\nadd x17, x17, _gp_name_" #name "@PAGEOFF\nb gp_first\n"
#else
#define GP_JUMP(name)                                                                                               \
    "adrp x16, gp_to_" #name "\nldr x16, [x16, :lo12:gp_to_" #name "]\ncbz x16, 1f\nbr x16\n"                       \
    "1:\nadrp x16, gp_to_" #name "\nadd x16, x16, :lo12:gp_to_" #name "\n"                                          \
    "adrp x17, gp_name_" #name "\nadd x17, x17, :lo12:gp_name_" #name "\nb gp_first\n"
#endif
#if defined(_WIN32)
#define GP_TRAMPOLINE(name)                                                                                         \
    __asm__(".text\n.globl " #name "\n.p2align 4\n" #name ":\n" GP_JUMP(name)                                       \
            ".section .drectve\n.ascii \" -export:" #name "\"\n.text\n");
#else
#define GP_TRAMPOLINE(name) __asm__(".text\n.globl " GP_ASM(name) "\n.p2align 4\n" GP_ASM(name) ":\n" GP_JUMP(name));
#endif
#define GP_CLANG(name) GP_TRAMPOLINE(name)
#include "generator-platform-libclang-symbols.h"
#undef GP_CLANG
