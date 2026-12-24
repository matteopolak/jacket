// DbgHelp looks for a PDB in the current folder and `_NT_SYMBOL_PATH`. A program names its PDB without a folder, so the
// folders of the loaded modules are added to the search path before the first lookup. The caller holds the lock that
// guards its DbgHelp session, which also guards these buffers; they are static, since a crash handler has little stack.
#ifndef JAI_WINDOWS_SYMBOL_FOLDERS_H
#define JAI_WINDOWS_SYMBOL_FOLDERS_H
#include <windows.h>
#include <dbghelp.h>
#include <wchar.h>

#define SYMBOL_PATH_CHARS 32768

static WCHAR symbol_search_path[SYMBOL_PATH_CHARS];
static WCHAR symbol_module_path[SYMBOL_PATH_CHARS];

static int symbol_path_holds(const WCHAR *folder, size_t length) {
    for (const WCHAR *at = symbol_search_path;;) {
        const WCHAR *end = wcschr(at, L';');
        size_t count = end != NULL ? (size_t)(end - at) : wcslen(at);
        if (count == length && CompareStringOrdinal(at, (int)count, folder, (int)length, TRUE) == CSTR_EQUAL) return 1;
        if (end == NULL) return 0;
        at = end + 1;
    }
}

static BOOL CALLBACK add_symbol_folder(PCWSTR name, DWORD64 base, PVOID context) {
    (void)name;
    (void)context;
    DWORD length = GetModuleFileNameW((HMODULE)(uintptr_t)base, symbol_module_path, SYMBOL_PATH_CHARS);
    if (length == 0 || length >= SYMBOL_PATH_CHARS) return TRUE;
    while (length > 0 && symbol_module_path[length - 1] != L'\\') --length;
    // A drive's root keeps its separator (`C:\`); other folders drop it.
    if (length > 3) --length;
    symbol_module_path[length] = 0;
    // `;` separates the entries, so a folder with one in its name cannot be an entry.
    if (length == 0 || wcschr(symbol_module_path, L';') != NULL || symbol_path_holds(symbol_module_path, length))
        return TRUE;
    size_t used = wcslen(symbol_search_path);
    if (used + 1 + length >= SYMBOL_PATH_CHARS) return TRUE;
    symbol_search_path[used] = L';';
    memcpy(symbol_search_path + used + 1, symbol_module_path, (length + 1) * sizeof(WCHAR));
    return TRUE;
}

// Keeps what the session's search path holds and adds the folder of every module it lists. Returns 0 when DbgHelp
// refuses, with the reason in `GetLastError`.
static int add_module_folders_to_symbol_path(HANDLE process) {
    return SymGetSearchPathW(process, symbol_search_path, SYMBOL_PATH_CHARS)
        && SymEnumerateModulesW64(process, add_symbol_folder, NULL)
        && SymSetSearchPathW(process, symbol_search_path);
}

#endif
