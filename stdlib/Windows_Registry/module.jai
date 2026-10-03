// The Windows registry functions and their constants are part of the `Windows` module, generated from `winreg.h`:
// `RegOpenKeyExW`, `RegGetValueA`, `KEY_READ`, `RRF_RT_REG_SZ`, `HKEY_CURRENT_USER` and the rest. This module
// declares nothing of its own, so a program that imports it beside `Windows` sees each name once.
//
// ```jai,no_run,only(windows)
// #import "Windows";
// #import "Windows_Registry";
//
// size: u32 = 4;
// major: u32;
// RegGetValueA(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "CurrentMajorVersionNumber", RRF_RT_REG_DWORD, null, *major, *size);
// ```
