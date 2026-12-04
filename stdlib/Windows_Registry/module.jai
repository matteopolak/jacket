// Bindings to the Windows registry functions in `advapi32`, and their constants.
//
// Only available on Windows. The functions return an [LSTATUS], 0 on success, and do no string
// conversion or buffer resizing: the caller passes buffers of the right size and closes every key it
// opens with [RegCloseKey].

#if OS == .WINDOWS {
    // The status the registry functions return; 0 means success, anything else is a Win32 error code.
    // Sources: [@luisthiamnye/butterytaskbar2, windows-extra.jai:283], [@onelivesleft/magispell, spellcheck.jai:729], [@arkaen/butterytaskbar2, windows-extra.jai:283]
    LSTATUS :: s32;

    // A set of `KEY_*` access rights.
    // Sources: [@onelivesleft/magispell, spellcheck.jai:979]
    REGSAM :: u32;

    // Closes a key opened with [RegOpenKeyExA] or [RegOpenKeyExW]. Returns an [LSTATUS].
    // Sources: [@creikey/fastcord, src/platform/platform_windows.jai:272]
    RegCloseKey :: (hKey: HKEY) -> LSTATUS #foreign advapi; @FreesArgument

    // Reads the name of one subkey of `hKey`, the one at `dwIndex`. Returns an [LSTATUS].
    //
    // Start at index 0 and increase it until the call fails. `lpcchName` holds the capacity of `lpName` in
    // characters on entry and the length of the name on return. `lpReserved` must be null; `lpClass`,
    // `lpcchClass` and `lpftLastWriteTime` may be null.
    RegEnumKeyExA :: (hKey: HKEY, dwIndex: DWORD, lpName: *u8, lpcchName: *DWORD, lpReserved: *DWORD, lpClass: *u8, lpcchClass: *DWORD, lpftLastWriteTime: *FILETIME) -> LSTATUS #foreign advapi;

    // Reads a value of the key `hkey`, or of its subkey `lpSubKey`, checking its type. Returns an
    // [LSTATUS].
    //
    // `dwFlags` holds the `RRF_RT_*` types the value may have; a value of any other type makes the call fail.
    // `pcbData` holds the size of `pvData` in bytes on entry and the size of the data on return. `pdwType`,
    // `pvData` and `pcbData` may be null.
    // Sources: [@creikey/fastcord, src/platform/platform_windows.jai:23]
    RegGetValueA :: (hkey: HKEY, lpSubKey: *u8, lpValue: *u8, dwFlags: DWORD, pdwType: *DWORD, pvData: *void, pcbData: *DWORD) -> LSTATUS #foreign advapi;

    // Opens the subkey `lpSubKey` of `hKey` for the access in `samDesired`. Returns an [LSTATUS].
    //
    // On success `phkResult` receives the key, which the caller closes with [RegCloseKey]. `lpSubKey` is a
    // zero-terminated ANSI string; [RegOpenKeyExW] takes a UTF-16 one. `ulOptions` is normally 0.
    // Sources: [@luisthiamnye/butterytaskbar2, config.jai:25], [@oooch/butterytaskbar2, config.jai:25], [@arkaen/butterytaskbar2, config.jai:25]
    RegOpenKeyExA :: (hKey: HKEY, lpSubKey: *u8, ulOptions: DWORD, samDesired: REGSAM, phkResult: *HKEY) -> LSTATUS #foreign advapi;

    // Opens the subkey `lpSubKey` of `hKey` for the access in `samDesired`, with a UTF-16 name. Returns an
    // [LSTATUS].
    //
    // On success `phkResult` receives the key, which the caller closes with [RegCloseKey]. See
    // [RegOpenKeyExA] for the ANSI form.
    RegOpenKeyExW :: (hKey: HKEY, lpSubKey: *u16, ulOptions: DWORD, samDesired: REGSAM, phkResult: *HKEY) -> LSTATUS #foreign advapi;

    // Reads the value `lpValueName` of the open key `hkey`. Returns an [LSTATUS].
    //
    // `lpType` receives the value's type. `lpcbData` holds the size of `lpData` in bytes on entry and the
    // size of the data on return; with a null `lpData` it only reports the size needed. `lpReserved` must
    // be null.
    // Sources: [@luisthiamnye/butterytaskbar2, config.jai:231], [@onelivesleft/magispell, spellcheck.jai:775], [@arkaen/butterytaskbar2, config.jai:231]
    RegQueryValueExA :: (hkey: HKEY, lpValueName: *u8, lpReserved: *DWORD, lpType: *DWORD, lpData: *u8, lpcbData: *DWORD) -> LSTATUS #foreign advapi;

    // Reads the value `lpValueName`, given as UTF-16, of the open key `hkey`. Returns an [LSTATUS].
    //
    // Takes the same arguments as [RegQueryValueExA]; `lpcbData` still counts bytes.
    RegQueryValueExW :: (hkey: HKEY, lpValueName: *u16, lpReserved: *DWORD, lpType: *DWORD, lpData: *u8, lpcbData: *DWORD) -> LSTATUS #foreign advapi;

    // Access right: create subkeys.
    KEY_CREATE_SUB_KEY :: 0x4;

    // Access right: list subkeys.
    KEY_ENUMERATE_SUB_KEYS :: 0x8;

    // Access right: the same as [KEY_READ].
    KEY_EXECUTE :: KEY_READ;

    // Access right: ask for change notifications.
    KEY_NOTIFY :: 0x0010;

    // Access right: read values.
    // Sources: [@luisthiamnye/butterytaskbar2, config.jai:224], [@onelivesleft/magispell, spellcheck.jai:704], [@arkaen/butterytaskbar2, config.jai:224]
    KEY_QUERY_VALUE :: 0x1;

    // Access right: read values, list subkeys and ask for change notifications, with read access to the
    // key's security.
    KEY_READ :: 0x20019;

    // Access right: write values.
    // Sources: [@luisthiamnye/butterytaskbar2, config.jai:25], [@oooch/butterytaskbar2, config.jai:25], [@arkaen/butterytaskbar2, config.jai:25]
    KEY_SET_VALUE :: 0x2;

    // Access flag: use the 32-bit view of the registry from a 64-bit program.
    KEY_WOW64_32KEY :: 0x0200;

    // Access flag: use the 64-bit view of the registry from a 32-bit program.
    KEY_WOW64_64KEY :: 0x0100;

    // Access right: write values and create subkeys, with write access to the key's security.
    // Sources: [@creikey/fastcord, src/platform/platform_windows.jai:270]
    KEY_WRITE :: 0x20006;

    // [RegGetValueA] flag: accept a 32-bit integer or binary value.
    RRF_RT_DWORD :: 0x00000018;

    // [RegGetValueA] flag: accept a 64-bit integer or binary value.
    RRF_RT_QWORD :: 0x00000048;

    // [RegGetValueA] flag: accept a 32-bit integer value.
    // Sources: [@creikey/fastcord, src/platform/platform_windows.jai:23]
    RRF_RT_REG_DWORD :: 0x00000010;

    // [RegGetValueA] flag: accept a string value.
    // Sources: [@creikey/fastcord, src/platform/platform_windows.jai:250]
    RRF_RT_REG_SZ :: 0x00000002;

    // Predefined key: file type and class registrations.
    HKEY_CLASSES_ROOT :: cast(HKEY) 0x80000000;

    // Predefined key: the current hardware profile.
    HKEY_CURRENT_CONFIG :: cast(HKEY) 0x80000005;

    // Predefined key: the settings of the current user.
    // Sources: [@creikey/fastcord, src/platform/platform_windows.jai:23]
    HKEY_CURRENT_USER :: cast(HKEY) 0x80000001;

    // Predefined key: the current user's settings that aren't roamed.
    HKEY_CURRENT_USER_LOCAL_SETTINGS :: cast(HKEY) 0x80000007;

    // Predefined key: dynamic data, kept for old Windows versions.
    HKEY_DYN_DATA :: cast(HKEY) 0x80000006;

    // Predefined key: the settings of this computer.
    // Sources: [@goldhorizon/focal, src/platform/windows.jai:173], [@52gearsent-svg/focus, src/platform/windows.jai:173], [@buzzwordchief/focus, src/platform/windows.jai:173]
    HKEY_LOCAL_MACHINE :: cast(HKEY) 0x80000002;

    // Predefined key: performance counters.
    HKEY_PERFORMANCE_DATA :: cast(HKEY) 0x80000004;

    // Predefined key: performance counter names in the system language.
    HKEY_PERFORMANCE_NLSTEXT :: cast(HKEY) 0x80000060;

    // Predefined key: performance counter names in English.
    HKEY_PERFORMANCE_TEXT :: cast(HKEY) 0x80000050;

    // Predefined key: the settings of every loaded user profile.
    HKEY_USERS :: cast(HKEY) 0x80000003;
}

#scope_file
#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api";

    HKEY :: Windows_Api.HKEY;
    DWORD :: Windows_Api.DWORD;
    FILETIME :: Windows_Api.FILETIME;
    advapi :: #system_library "advapi32"; @native(external)
}
