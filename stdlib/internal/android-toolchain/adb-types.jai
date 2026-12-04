// Holds the version strings from `adb version` and the path of the executable.
Adb_Version_Info :: struct {
    tool_version: string;
    protocol_version: string;
    exe_path: string;
}

// Describes one device from `adb devices -l`.
//
// The strings are empty when `adb` did not report them.
Adb_Device :: struct {
    Connection_State :: enum {
        CONNECTING :: 0;
        AUTHORIZING :: 1;
        UNAUTHORIZED :: 2;
        NOPERM :: 3;
        OFFLINE :: 4;
        BOOTLOADER :: 5;
        DEVICE :: 6;
        HOST :: 7;
        RECOVERY :: 8;
        SIDELOAD :: 9;
        UNKNOWN :: 10;
        READY :: DEVICE;
    }
    serial: string;
    connection_state: Connection_State;
    product_name: string;
    model_name: string;
    device_name: string;
    transport_id: int;
}

// Lists the values of the `-z` compression option of `adb push` and `adb pull`.
//
// `.UNSPECIFIED` passes no option.
Adb_Compression_Algorithm :: enum {
    UNSPECIFIED :: 0;
    ANY :: 1;
    NONE :: 2;
    BROTLI :: 3;
    LZ4 :: 4;
    ZSTD :: 5;
}

// Stored in this single public module instance, used directly by all operations.
__adb_path: string;
// The serial number of the device `adb` commands are sent to. When it is empty, `adb` picks the
// only device.
adb_device_serial: string;
// Set to print each `adb` command before it runs.
adb_be_verbose := !true;
