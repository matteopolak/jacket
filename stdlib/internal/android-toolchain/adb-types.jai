#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// One device row of `adb devices -l`. A string is empty when `adb` did not report it.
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

// Values of the `-z` compression option of `adb push` and `adb pull`. `.UNSPECIFIED` passes no option.
Tc_Adb_Compression_Algorithm :: enum {
    UNSPECIFIED :: 0;
    ANY :: 1;
    NONE :: 2;
    BROTLI :: 3;
    LZ4 :: 4;
    ZSTD :: 5;
}

// Path of the `adb` executable, shared by every operation.
Tc___adb_path: string;

// Serial of the device that `adb` commands target. When empty, `adb` uses the only connected device.
Tc_adb_device_serial: string;

// Set to echo each `adb` command before it runs.
Tc_adb_be_verbose := !true;
