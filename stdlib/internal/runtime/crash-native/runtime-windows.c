// Independent native exception diagnostics against the public Windows SDK.
#define WIN32_LEAN_AND_MEAN
// GetCurrentThreadStackLimits is declared only for Windows 8 and later; MinGW headers default lower.
#if !defined(_WIN32_WINNT) || _WIN32_WINNT < 0x0602
#undef _WIN32_WINNT
#define _WIN32_WINNT 0x0602
#endif
#include <windows.h>
#include <dbghelp.h>
// A program that links the static archive gets DbgHelp from here; the DLL links it itself.
#if defined(JAI_STATIC_CRASH_RUNTIME)
#pragma comment(lib, "dbghelp")
#endif
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include "stack-iteration.h"
#include "crash-windows.h"
#include "windows-symbol-folders.h"

#if defined(_M_ARM64) || defined(__aarch64__)
_Static_assert(sizeof(CONTEXT) == 912, "public ARM64 context ABI");
_Static_assert(offsetof(CONTEXT, Fp) == 240, "public frame pointer offset");
_Static_assert(offsetof(CONTEXT, Sp) == 256, "public stack pointer offset");
_Static_assert(offsetof(CONTEXT, Pc) == 264, "public instruction pointer offset");
typedef LONG (NTAPI *unwind_function)(DWORD, DWORD64, DWORD64, PRUNTIME_FUNCTION,
    PCONTEXT, PBOOLEAN, PVOID *, PDWORD64, PKNONVOLATILE_CONTEXT_POINTERS,
    PDWORD64, PDWORD64, PEXCEPTION_ROUTINE *, DWORD);
static unwind_function unwind_frame;
#define CRASH_ARM64 1
#elif defined(_M_X64) || defined(__x86_64__)
#define CRASH_ARM64 0
_Static_assert(sizeof(CONTEXT) == 1232, "public x64 context ABI");
_Static_assert(offsetof(CONTEXT, Rsp) == 152, "public stack pointer offset");
_Static_assert(offsetof(CONTEXT, Rbp) == 160, "public frame pointer offset");
_Static_assert(offsetof(CONTEXT, Rip) == 248, "public instruction pointer offset");
#else
#error The Windows crash handler requires x64 or ARM64
#endif
_Static_assert(sizeof(STACKFRAME64) == 264, "public stack frame ABI");
_Static_assert(sizeof(EXCEPTION_RECORD) == 152, "public exception ABI");

static DWORD initialization;
static LONG reporting;
static HANDLE requested_process;
static HANDLE symbol_process;
static LPTOP_LEVEL_EXCEPTION_FILTER installed_filter;
static LPTOP_LEVEL_EXCEPTION_FILTER previous_filter;
static UINT previous_error_mode;
static SRWLOCK lifecycle_lock = SRWLOCK_INIT;
// DbgHelp is single-threaded. Normal calls wait; a fault must never deadlock
// if it interrupted a thread already inside the symbol engine.
static SRWLOCK symbol_lock = SRWLOCK_INIT;

// Stops the process when stderr itself has failed: diagnostics cannot continue.
static void write_failed(void) {
    if (!TerminateProcess(GetCurrentProcess(), ERROR_WRITE_FAULT)) ExitProcess(ERROR_WRITE_FAULT);
    ExitProcess(ERROR_WRITE_FAULT);
}

// The character a console write left half done, as in internal/runtime/utf16-stream: the code
// point so far, the continuation bytes still needed and the range the next one must fall in.
static struct { uint32_t code; uint8_t needed, lower, upper; } console_decoder = {0, 0, 0x80, 0xbf};

// Converts UTF-8 to UTF-16 into `wide` (room for `capacity` units, at least 2) and returns the
// bytes read; a character cut at the end stays in `console_decoder`, and each maximal invalid
// part becomes one U+FFFD.
static DWORD utf8_to_utf16(const unsigned char *bytes, DWORD count, WCHAR *wide, DWORD capacity, DWORD *units) {
    DWORD consumed = 0, made = 0;
    while (consumed < count) {
        unsigned char byte = bytes[consumed];
        DWORD room = console_decoder.needed == 0 && byte < 0x80 ? 1 : 2;
        if (capacity - made < room) break;
        ++consumed;
        if (console_decoder.needed == 0) {
            if (byte < 0x80) {
                wide[made++] = byte;
            } else if (byte >= 0xc2 && byte <= 0xdf) {
                console_decoder.needed = 1;
                console_decoder.code = byte & 0x1f;
            } else if (byte >= 0xe0 && byte <= 0xef) {
                if (byte == 0xe0) console_decoder.lower = 0xa0;
                if (byte == 0xed) console_decoder.upper = 0x9f;
                console_decoder.needed = 2;
                console_decoder.code = byte & 0x0f;
            } else if (byte >= 0xf0 && byte <= 0xf4) {
                if (byte == 0xf0) console_decoder.lower = 0x90;
                if (byte == 0xf4) console_decoder.upper = 0x8f;
                console_decoder.needed = 3;
                console_decoder.code = byte & 0x07;
            } else {
                wide[made++] = 0xfffd;
            }
            continue;
        }
        if (byte < console_decoder.lower || byte > console_decoder.upper) {
            // The sequence so far is one invalid part; `byte` starts over.
            console_decoder.code = 0;
            console_decoder.needed = 0;
            console_decoder.lower = 0x80;
            console_decoder.upper = 0xbf;
            wide[made++] = 0xfffd;
            --consumed;
            continue;
        }
        console_decoder.lower = 0x80;
        console_decoder.upper = 0xbf;
        console_decoder.code = (console_decoder.code << 6) | (byte & 0x3f);
        if (--console_decoder.needed != 0) continue;
        uint32_t code = console_decoder.code;
        console_decoder.code = 0;
        if (code < 0x10000) {
            wide[made++] = (WCHAR)code;
        } else {
            code -= 0x10000;
            wide[made++] = (WCHAR)(0xd800 | (code >> 10));
            wide[made++] = (WCHAR)(0xdc00 | (code & 0x3ff));
        }
    }
    *units = made;
    return consumed;
}

// Writes to stderr: a console gets UTF-16 through WriteConsoleW, so UTF-8 shows in any code page;
// a pipe or file gets the bytes unchanged.
static void write_bytes(const char *data, DWORD count) {
    HANDLE output = GetStdHandle(STD_ERROR_HANDLE);
    DWORD mode = 0;
    if (GetConsoleMode(output, &mode)) {
        while (count != 0) {
            WCHAR wide[512];
            DWORD units = 0;
            DWORD consumed = utf8_to_utf16((const unsigned char *)data, count, wide, 512, &units);
            for (DWORD done = 0; done < units;) {
                DWORD written = 0;
                if (!WriteConsoleW(output, wide + done, units - done, &written, NULL) || written == 0) write_failed();
                done += written;
            }
            data += consumed;
            count -= consumed;
        }
        return;
    }
    while (count != 0) {
        DWORD written = 0;
        if (!WriteFile(output, data, count, &written, NULL) || written == 0) write_failed();
        data += written;
        count -= written;
    }
}

#define WRITE_TEXT(text) write_bytes((text), (DWORD)(sizeof(text) - 1))

static void write_hex(uint64_t value) {
    char text[18] = {'0', 'x'};
    static const char digits[] = "0123456789abcdef";
    for (unsigned i = 0; i < 16; ++i) {
        text[17 - i] = digits[value & 15];
        value >>= 4;
    }
    write_bytes(text, sizeof(text));
}

static void write_frame(HANDLE process, DWORD64 address) {
    WRITE_TEXT("  ");
    write_hex(address);
    // The wide lookup: the narrow one gives the name in the ANSI code page, which loses any
    // character outside it.
    _Alignas(SYMBOL_INFOW) unsigned char storage[sizeof(SYMBOL_INFOW) + 1024 * sizeof(WCHAR)] = {0};
    SYMBOL_INFOW *symbol = (SYMBOL_INFOW *)storage;
    symbol->SizeOfStruct = sizeof(SYMBOL_INFOW);
    symbol->MaxNameLen = 1024;
    DWORD64 displacement = 0;
    if (SymFromAddrW(process, address, &displacement, symbol)) {
        WRITE_TEXT(" ");
        int length = (int)symbol->NameLen;
        if (length > 1023) length = 1023;
        // A UTF-16 unit takes at most 3 UTF-8 bytes; a lone surrogate becomes U+FFFD.
        char name[1023 * 3];
        int bytes = WideCharToMultiByte(CP_UTF8, 0, symbol->Name, length, name, (int)sizeof(name), NULL, NULL);
        write_bytes(name, (DWORD)bytes);
        WRITE_TEXT(" + ");
        write_hex(displacement);
    }
    WRITE_TEXT("\n");
}

typedef struct {
    CONTEXT context;
    STACKFRAME64 frame;
    HANDLE process;
    HANDLE thread;
#if CRASH_ARM64
    DWORD64 low, high;
#endif
} native_walk;

static int advance_frame(void *data, platform_stack_frame *frame) {
    native_walk *walk = data;
#if CRASH_ARM64
    CONTEXT *context = &walk->context;
    if (context->Sp < walk->low || context->Sp >= walk->high || (context->Sp & 15) != 0) {
        WRITE_TEXT("invalid native stack bounds\n");
        return 0;
    }
    DWORD64 image_base = 0, establisher = 0;
    PRUNTIME_FUNCTION function = RtlLookupFunctionEntry(context->Pc, &image_base, NULL);
    PVOID handler_data = NULL;
    DWORD64 previous_sp = context->Sp;
    LONG status = unwind_frame(UNW_FLAG_NHANDLER, image_base, context->Pc,
        function, context, NULL, &handler_data, &establisher, NULL,
        &walk->low, &walk->high, NULL, 0);
    if (status != 0) {
        WRITE_TEXT("native unwind failed: ");
        write_hex((uint32_t)status);
        WRITE_TEXT("\n");
        return 0;
    }
    if (context->Sp < previous_sp) {
        WRITE_TEXT("native unwind moved backwards\n");
        return 0;
    }
    frame->pc = context->Pc;
    frame->sp = context->Sp;
#else
    if (!StackWalk64(IMAGE_FILE_MACHINE_AMD64, walk->process, walk->thread,
        &walk->frame, &walk->context, NULL, SymFunctionTableAccess64, SymGetModuleBase64, NULL)) return 0;
    frame->pc = walk->frame.AddrPC.Offset;
    frame->sp = walk->frame.AddrStack.Offset;
#endif
    return 1;
}

static void emit_frame(void *data, platform_stack_frame frame) {
    native_walk *walk = data;
    write_frame(walk->process, frame.pc);
}

static void walk_stack(const void *source, int skips, HANDLE process) {
    if (source == NULL) return;
    // Modules are registered when a report is made, not at start-up: listing them then races with
    // a thread that loads a library, which makes `SymInitialize` fail, and a library loaded after
    // start-up would otherwise be missing from the report.
    SymRefreshModuleList(process);
    if (!add_module_folders_to_symbol_path(process))
        WRITE_TEXT("symbol search path not set; frames may be unnamed\n");
    native_walk walk = {0};
    // Public byte-shaped contexts need not have the SDK's alignment. Copy into
    // aligned native storage; never modify or reinterpret a foreign record.
    memcpy(&walk.context, source, sizeof(walk.context));
    walk.process = process;
    walk.thread = GetCurrentThread();
#if CRASH_ARM64
    ULONG_PTR low, high;
    GetCurrentThreadStackLimits(&low, &high);
    walk.low = low;
    walk.high = high;
    // A call through a null or stale function pointer faults at an address no module holds, so
    // nothing can unwind it; the call left its return address in the link register, and the walk
    // starts from the caller instead. The stack is still the caller's.
    if (SymGetModuleBase64(process, walk.context.Pc) == 0 && SymGetModuleBase64(process, walk.context.Lr) != 0) {
        WRITE_TEXT("(the faulting address is in no module; starting from its caller)\n");
        walk.context.Pc = walk.context.Lr;
    }
    platform_stack_frame first = {walk.context.Pc, walk.context.Sp};
#else
    // A call through a null or stale function pointer faults at an address no module holds, so
    // nothing can unwind it; the call left its return address on top of the stack, and the walk
    // starts from the caller instead.
    if (SymGetModuleBase64(process, walk.context.Rip) == 0 && walk.context.Rsp != 0) {
        DWORD64 caller = 0;
        SIZE_T read = 0;
        if (ReadProcessMemory(GetCurrentProcess(), (LPCVOID)(uintptr_t)walk.context.Rsp, &caller,
                sizeof(caller), &read) && read == sizeof(caller) && SymGetModuleBase64(process, caller) != 0) {
            WRITE_TEXT("(the faulting address is in no module; starting from its caller)\n");
            walk.context.Rip = caller;
            walk.context.Rsp += sizeof(caller);
        }
    }
    walk.frame.AddrPC.Offset = walk.context.Rip;
    walk.frame.AddrStack.Offset = walk.context.Rsp;
    walk.frame.AddrFrame.Offset = walk.context.Rbp;
    walk.frame.AddrPC.Mode = walk.frame.AddrStack.Mode = walk.frame.AddrFrame.Mode = AddrModeFlat;
    platform_stack_frame first = {walk.context.Rip, walk.context.Rsp};
#endif
    enum platform_stack_result result = platform_stack_iterate(first, skips, &walk, advance_frame, emit_frame);
    if (result == PLATFORM_STACK_STALLED) WRITE_TEXT("native unwind made no progress\n");
    if (result == PLATFORM_STACK_LIMIT) WRITE_TEXT("native stack truncated at 64 frames\n");
}

__declspec(dllexport) void platform_io_windows_crash_backtrace(const void *source, int skips, void *process) {
    AcquireSRWLockExclusive(&symbol_lock);
    if (initialization == 2 && process == requested_process)
        walk_stack(source, skips, symbol_process);
    else
        WRITE_TEXT("symbol engine is not initialized\n");
    ReleaseSRWLockExclusive(&symbol_lock);
}

__declspec(dllexport) LONG platform_io_windows_crash_handle(void *pointers, void *snapshot, void *process) {
    EXCEPTION_POINTERS *exception = pointers;
    if (exception == NULL || exception->ExceptionRecord == NULL || exception->ContextRecord == NULL)
        return EXCEPTION_CONTINUE_SEARCH;
    if (InterlockedCompareExchange(&reporting, 1, 0) != 0) return EXCEPTION_CONTINUE_SEARCH;
    if (snapshot != NULL) memcpy(snapshot, exception->ContextRecord, sizeof(CONTEXT));
    if (exception->ExceptionRecord->ExceptionCode == EXCEPTION_STACK_OVERFLOW) {
        WRITE_TEXT("stack overflow");
    } else {
        WRITE_TEXT("Windows exception ");
        write_hex(exception->ExceptionRecord->ExceptionCode);
        WRITE_TEXT(" at ");
        write_hex((uintptr_t)exception->ExceptionRecord->ExceptionAddress);
    }
    WRITE_TEXT("\nnative stack:\n");
    if (TryAcquireSRWLockExclusive(&symbol_lock)) {
        if (initialization == 2 && process == requested_process)
            walk_stack(exception->ContextRecord, 0, symbol_process);
        else
            WRITE_TEXT("symbol engine is not initialized\n");
        ReleaseSRWLockExclusive(&symbol_lock);
    } else {
        WRITE_TEXT("symbol engine is busy; stack unavailable\n");
    }
    InterlockedExchange(&reporting, 0);
    return EXCEPTION_EXECUTE_HANDLER;
}

// The handler runs on the faulting thread, so each thread keeps this much stack in reserve for it.
#define HANDLER_STACK_GUARANTEE (128 * 1024)

static void reserve_handler_stack(void) {
    ULONG guarantee = HANDLER_STACK_GUARANTEE;
    SetThreadStackGuarantee(&guarantee);
}

__declspec(dllexport) void platform_io_windows_crash_attach_thread(void) {
    if (initialization == 2) reserve_handler_stack();
}

__declspec(dllexport) DWORD platform_io_windows_crash_prepare(void *process) {
    AcquireSRWLockExclusive(&lifecycle_lock);
    if (initialization == 2) {
        DWORD error = process == requested_process ? ERROR_SUCCESS : ERROR_INVALID_PARAMETER;
        ReleaseSRWLockExclusive(&lifecycle_lock);
        return error;
    }
#if CRASH_ARM64
    HMODULE ntdll = GetModuleHandleW(L"ntdll.dll");
    FARPROC entry = ntdll == NULL ? NULL : GetProcAddress(ntdll, "RtlVirtualUnwind2");
    if (entry == NULL) {
        ReleaseSRWLockExclusive(&lifecycle_lock);
        return ERROR_PROC_NOT_FOUND;
    }
    _Static_assert(sizeof(entry) == sizeof(unwind_frame), "native function pointer ABI");
    memcpy(&unwind_frame, &entry, sizeof(entry));
#endif
    HANDLE session = NULL;
    HANDLE caller = GetCurrentProcess();
    if (!DuplicateHandle(caller, process, caller, &session, 0, FALSE, DUPLICATE_SAME_ACCESS)) {
        DWORD error = GetLastError();
        ReleaseSRWLockExclusive(&lifecycle_lock);
        return error == ERROR_SUCCESS ? ERROR_GEN_FAILURE : error;
    }
    AcquireSRWLockExclusive(&symbol_lock);
    DWORD error = ERROR_SUCCESS;
    // Deferred loads: a module's symbols are read only when a crash first looks one up. The
    // modules themselves are listed when a report is made (`walk_stack`), so start-up neither
    // costs ~25 ms and ~10 MiB for every program nor can fail when another thread loads a library.
    SymSetOptions(SymGetOptions() | SYMOPT_DEFERRED_LOADS);
    if (!SymInitialize(session, NULL, FALSE)) {
        error = GetLastError();
        if (error == ERROR_SUCCESS) error = ERROR_GEN_FAILURE;
        if (!CloseHandle(session))
            WRITE_TEXT("symbol session close failed after initialization error\n");
    } else {
        requested_process = process;
        symbol_process = session;
        previous_error_mode = SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        initialization = 2;
        reserve_handler_stack();
    }
    ReleaseSRWLockExclusive(&symbol_lock);
    ReleaseSRWLockExclusive(&lifecycle_lock);
    return error;
}

__declspec(dllexport) void platform_io_windows_crash_install(void *filter) {
    LPTOP_LEVEL_EXCEPTION_FILTER handler = (LPTOP_LEVEL_EXCEPTION_FILTER)filter;
    AcquireSRWLockExclusive(&lifecycle_lock);
    LPTOP_LEVEL_EXCEPTION_FILTER current = SetUnhandledExceptionFilter(handler);
    if (current != installed_filter) previous_filter = current;
    installed_filter = handler;
    ReleaseSRWLockExclusive(&lifecycle_lock);
}

__declspec(dllexport) DWORD platform_io_windows_crash_finish(void) {
    AcquireSRWLockExclusive(&lifecycle_lock);
    if (initialization != 2) {
        ReleaseSRWLockExclusive(&lifecycle_lock);
        return ERROR_INVALID_STATE;
    }
    AcquireSRWLockExclusive(&symbol_lock);
    if (installed_filter != NULL) {
        LPTOP_LEVEL_EXCEPTION_FILTER current = SetUnhandledExceptionFilter(previous_filter);
        if (current != installed_filter) SetUnhandledExceptionFilter(current);
    }
    SetErrorMode(previous_error_mode);
    DWORD error = ERROR_SUCCESS;
    if (!SymCleanup(symbol_process)) {
        error = GetLastError();
        if (error == ERROR_SUCCESS) error = ERROR_GEN_FAILURE;
    }
    if (!CloseHandle(symbol_process)) {
        DWORD close_error = GetLastError();
        if (error == ERROR_SUCCESS)
            error = close_error == ERROR_SUCCESS ? ERROR_GEN_FAILURE : close_error;
        else
            WRITE_TEXT("symbol session close failed after symbol cleanup error\n");
    }
    initialization = 0;
    requested_process = NULL;
    symbol_process = NULL;
    installed_filter = NULL;
    previous_filter = NULL;
    ReleaseSRWLockExclusive(&symbol_lock);
    ReleaseSRWLockExclusive(&lifecycle_lock);
    return error;
}

__declspec(dllexport) int platform_io_windows_crash_section(const void *pointer, int *readonly, const char **name, uint64_t *length) {
    *readonly = 0;
    *name = NULL;
    *length = 0;
    const unsigned char *base = (const unsigned char *)GetModuleHandleW(NULL);
    if (base == NULL || pointer == NULL) return 0;
    const IMAGE_DOS_HEADER *dos = (const IMAGE_DOS_HEADER *)base;
    if (dos->e_magic != IMAGE_DOS_SIGNATURE || dos->e_lfanew <= 0) return 0;
    const IMAGE_NT_HEADERS64 *nt = (const IMAGE_NT_HEADERS64 *)(base + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE || nt->OptionalHeader.Magic != IMAGE_NT_OPTIONAL_HDR64_MAGIC) return 0;
    uintptr_t address = (uintptr_t)pointer;
    if (address < (uintptr_t)base || address - (uintptr_t)base >= nt->OptionalHeader.SizeOfImage) return 0;
    uintptr_t offset = address - (uintptr_t)base;
    const IMAGE_SECTION_HEADER *section = IMAGE_FIRST_SECTION(nt);
    for (unsigned i = 0; i < nt->FileHeader.NumberOfSections; ++i) {
        uint64_t start = section[i].VirtualAddress;
        uint64_t size = section[i].Misc.VirtualSize;
        if (start + size > nt->OptionalHeader.SizeOfImage) return 0;
        if (offset >= start && offset - start < size) {
            *readonly = (section[i].Characteristics & IMAGE_SCN_MEM_WRITE) == 0;
            *name = (const char *)section[i].Name;
            while (*length < IMAGE_SIZEOF_SHORT_NAME && section[i].Name[*length] != 0) ++*length;
            return 1;
        }
    }
    return 0;
}
