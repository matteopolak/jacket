// Bindings to the Windows registry functions in `advapi32`, and their constants.
//
// Only available on Windows. The functions return an [LSTATUS], 0 on success, and do no string
// conversion or buffer resizing: the caller passes buffers of the right size and closes every key it
// opens with [RegCloseKey].

#if OS == .WINDOWS {
    // The status the registry functions return; 0 means success, anything else is a Win32 error code.
    // Sources: [@code-247, windows-extra.jai:283], [@code-300, spellcheck.jai:729], [@code-23, windows-extra.jai:283]
    LSTATUS :: ABI.LSTATUS;

    // A set of `KEY_*` access rights.
    // Sources: [@code-300, spellcheck.jai:979]
    REGSAM :: ABI.REGSAM;

    // Closes a key opened with [RegOpenKeyExA] or [RegOpenKeyExW]. Returns an [LSTATUS].
    // Sources: [@code-72, src/platform/platform_windows.jai:272], [@code-247, config.jai:30], [@code-300, spellcheck.jai:706]
    RegCloseKey :: ABI.RegCloseKey;

    // Reads the name of one subkey of `hKey`, the one at `dwIndex`. Returns an [LSTATUS].
    //
    // Start at index 0 and increase it until the call fails. `lpcchName` holds the capacity of `lpName` in
    // characters on entry and the length of the name on return. `lpReserved` must be null; `lpClass`,
    // `lpcchClass` and `lpftLastWriteTime` may be null.
    RegEnumKeyExA :: ABI.RegEnumKeyExA;

    // Reads a value of the key `hkey`, or of its subkey `lpSubKey`, checking its type. Returns an
    // [LSTATUS].
    //
    // `dwFlags` holds the `RRF_RT_*` types the value may have; a value of any other type makes the call fail.
    // `pcbData` holds the size of `pvData` in bytes on entry and the size of the data on return. `pdwType`,
    // `pvData` and `pcbData` may be null.
    // Sources: [@code-72, src/platform/platform_windows.jai:23], [@code-138, modules/forbear/module.jai:610], [@code-6, src/platform/windows.jai:186]
    RegGetValueA :: ABI.RegGetValueA;

    // Opens the subkey `lpSubKey` of `hKey` for the access in `samDesired`. Returns an [LSTATUS].
    //
    // On success `phkResult` receives the key, which the caller closes with [RegCloseKey]. `lpSubKey` is a
    // zero-terminated ANSI string; [RegOpenKeyExW] takes a UTF-16 one. `ulOptions` is normally 0.
    // Sources: [@code-247, config.jai:25], [@code-301, config.jai:25], [@code-23, config.jai:25]
    RegOpenKeyExA :: ABI.RegOpenKeyExA;

    // Opens the subkey `lpSubKey` of `hKey` for the access in `samDesired`, with a UTF-16 name. Returns an
    // [LSTATUS].
    //
    // On success `phkResult` receives the key, which the caller closes with [RegCloseKey]. See
    // [RegOpenKeyExA] for the ANSI form.
    RegOpenKeyExW :: ABI.RegOpenKeyExW;

    // Reads the value `lpValueName` of the open key `hkey`. Returns an [LSTATUS].
    //
    // `lpType` receives the value's type. `lpcbData` holds the size of `lpData` in bytes on entry and the
    // size of the data on return; with a null `lpData` it only reports the size needed. `lpReserved` must
    // be null.
    // Sources: [@code-247, config.jai:231], [@code-300, spellcheck.jai:775], [@code-23, config.jai:231]
    RegQueryValueExA :: ABI.RegQueryValueExA;

    // Reads the value `lpValueName`, given as UTF-16, of the open key `hkey`. Returns an [LSTATUS].
    //
    // Takes the same arguments as [RegQueryValueExA]; `lpcbData` still counts bytes.
    RegQueryValueExW :: ABI.RegQueryValueExW;

    // Access right: create subkeys.
    KEY_CREATE_SUB_KEY :: ABI.KEY_CREATE_SUB_KEY;

    // Access right: list subkeys.
    KEY_ENUMERATE_SUB_KEYS :: ABI.KEY_ENUMERATE_SUB_KEYS;

    // Access right: the same as [KEY_READ].
    KEY_EXECUTE :: ABI.KEY_EXECUTE;

    // Access right: ask for change notifications.
    KEY_NOTIFY :: ABI.KEY_NOTIFY;

    // Access right: read values.
    // Sources: [@code-247, config.jai:224], [@code-300, spellcheck.jai:704], [@code-23, config.jai:224]
    KEY_QUERY_VALUE :: ABI.KEY_QUERY_VALUE;

    // Access right: read values, list subkeys and ask for change notifications, with read access to the
    // key's security.
    KEY_READ :: ABI.KEY_READ;

    // Access right: write values.
    // Sources: [@code-247, config.jai:25], [@code-301, config.jai:25], [@code-23, config.jai:25]
    KEY_SET_VALUE :: ABI.KEY_SET_VALUE;

    // Access flag: use the 32-bit view of the registry from a 64-bit program.
    KEY_WOW64_32KEY :: ABI.KEY_WOW64_32KEY;

    // Access flag: use the 64-bit view of the registry from a 32-bit program.
    KEY_WOW64_64KEY :: ABI.KEY_WOW64_64KEY;

    // Access right: write values and create subkeys, with write access to the key's security.
    // Sources: [@code-72, src/platform/platform_windows.jai:270]
    KEY_WRITE :: ABI.KEY_WRITE;

    // [RegGetValueA] flag: accept a 32-bit integer or binary value.
    RRF_RT_DWORD :: ABI.RRF_RT_DWORD;

    // [RegGetValueA] flag: accept a 64-bit integer or binary value.
    RRF_RT_QWORD :: ABI.RRF_RT_QWORD;

    // [RegGetValueA] flag: accept a 32-bit integer value.
    // Sources: [@code-72, src/platform/platform_windows.jai:23], [@code-138, modules/forbear/module.jai:614]
    RRF_RT_REG_DWORD :: ABI.RRF_RT_REG_DWORD;

    // [RegGetValueA] flag: accept a string value.
    // Sources: [@code-72, src/platform/platform_windows.jai:250], [@code-6, src/platform/windows.jai:186], [@code-43, src/platform/windows.jai:186]
    RRF_RT_REG_SZ :: ABI.RRF_RT_REG_SZ;

    // Predefined key: file type and class registrations.
    HKEY_CLASSES_ROOT :: ABI.HKEY_CLASSES_ROOT;

    // Predefined key: the current hardware profile.
    HKEY_CURRENT_CONFIG :: ABI.HKEY_CURRENT_CONFIG;

    // Predefined key: the settings of the current user.
    // Sources: [@code-72, src/platform/platform_windows.jai:23], [@code-247, config.jai:25], [@code-300, spellcheck.jai:704]
    HKEY_CURRENT_USER :: ABI.HKEY_CURRENT_USER;

    // Predefined key: the current user's settings that aren't roamed.
    HKEY_CURRENT_USER_LOCAL_SETTINGS :: ABI.HKEY_CURRENT_USER_LOCAL_SETTINGS;

    // Predefined key: dynamic data, kept for old Windows versions.
    HKEY_DYN_DATA :: ABI.HKEY_DYN_DATA;

    // Predefined key: the settings of this computer.
    // Sources: [@code-144, src/platform/windows.jai:173], [@code-6, src/platform/windows.jai:173], [@code-43, src/platform/windows.jai:173]
    HKEY_LOCAL_MACHINE :: ABI.HKEY_LOCAL_MACHINE;

    // Predefined key: performance counters.
    HKEY_PERFORMANCE_DATA :: ABI.HKEY_PERFORMANCE_DATA;

    // Predefined key: performance counter names in the system language.
    HKEY_PERFORMANCE_NLSTEXT :: ABI.HKEY_PERFORMANCE_NLSTEXT;

    // Predefined key: performance counter names in English.
    HKEY_PERFORMANCE_TEXT :: ABI.HKEY_PERFORMANCE_TEXT;

    // Predefined key: the settings of every loaded user profile.
    HKEY_USERS :: ABI.HKEY_USERS;
}

#scope_file
#if OS == .WINDOWS ABI :: #import "internal/windows-registry/abi";
