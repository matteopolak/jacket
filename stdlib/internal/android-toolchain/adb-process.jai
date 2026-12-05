#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Lists the devices reported by `adb devices -l`.
//
// With `return_only_ready_devices`, devices that are not in the `.READY` state are skipped. The returned
// array and its strings live in temporary storage. Returns `false` and an empty array when `adb` fails; a
// malformed listing also fails an assertion.
list_adb_devices :: (return_only_ready_devices := false) -> bool, [] Adb_Device {
    success, output, errors := adb("devices", "-l");

    defer free(output);
    defer free(errors);
    devices: [..] Adb_Device;

    defer array_free(devices);

    if !success return false, .{};

    rest := copy_temporary_string(output);
    if pop_line(*rest) != "List of devices attached" {
        report_adb_fault("invalid ADB device list heading");
        return false, .{};
    }

    while rest.count > 0 {
        line := pop_line(*rest);
        if line.count == 0 continue;

        serial := pop_word(*line);
        state := pop_word(*line);

        if serial.count == 0 || state.count == 0 {
            report_adb_fault("ADB device row requires serial and state");
            return false, .{};
        }

        device: Adb_Device;
        device.connection_state = connection_state_from(state);
        if return_only_ready_devices && device.connection_state != .READY continue;

        device.serial = serial;

        while line.count > 0 {
            item := pop_word(*line);
            if has_prefix(item, "product:") {
                device.product_name = strip_prefix(item, "product:");
            } else if has_prefix(item, "model:") {
                device.model_name = strip_prefix(item, "model:");
            } else if has_prefix(item, "device:") {
                device.device_name = strip_prefix(item, "device:");
            } else if has_prefix(item, "transport_id:") {
                number, valid, tail := to_integer(strip_prefix(item, "transport_id:"));
                if !valid || tail.count != 0 || number < 0 {
                    report_adb_fault("invalid ADB device transport ID");
                    return false, .{};
                }

                device.transport_id = number;
            }
        }

        array_add(*devices, device);
    }

    if devices.count == 0 return true, .{};

    storage := cast(*Adb_Device) temporary_alloc(devices.count * size_of(Adb_Device));
    if !storage return false, .{};

    memcpy(storage, devices.data, devices.count * size_of(Adb_Device));

    return true, .{ devices.count, storage };
}

#scope_module
has_prefix :: (text: string, prefix: string) -> bool {
    if text.count < prefix.count return false;
    for pos: 0..prefix.count - 1 if text[pos] != prefix[pos] return false;
    return true;
}

// Removes the first line from `rest` and returns it without its line ending.
pop_line :: (rest: *string) -> string {
    length: s64;
    while length < rest.count && rest.data[length] != 10 length += 1;

    line := string.{ length, rest.data };
    consumed := min(length + 1, rest.count);

    rest.data += consumed;
    rest.count -= consumed;
    if line.count > 0 && line[line.count - 1] == #char "\r" line.count -= 1;

    return line;
}

// Skips leading blanks in `rest`, then removes and returns the next blank-separated word.
pop_word :: (rest: *string) -> string {
    while rest.count > 0 && (rest.data[0] == 32 || rest.data[0] == 9 || rest.data[0] == 13 || rest.data[0] == 10) {
        rest.data += 1;
        rest.count -= 1;
    }

    length: s64;
    while length < rest.count && rest.data[length] != 32 && rest.data[length] != 9 && rest.data[length] != 13 && rest.data[length] != 10 length += 1;

    word := string.{ length, rest.data };

    rest.data += length;
    rest.count -= length;

    return word;
}

report_adb_fault :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}

strip_prefix :: (text: string, prefix: string) -> string {
    return .{ text.count - prefix.count, text.data + prefix.count };
}

connection_state_from :: (word: string) -> Adb_Device.Connection_State {
    if word == "device" return .DEVICE;
    if word == "offline" return .OFFLINE;
    if word == "unauthorized" return .UNAUTHORIZED;
    if word == "authorizing" return .AUTHORIZING;
    if word == "connecting" return .CONNECTING;
    if word == "no" || word == "noperm" return .NOPERM;
    if word == "bootloader" return .BOOTLOADER;
    if word == "host" return .HOST;
    if word == "recovery" return .RECOVERY;
    if word == "sideload" return .SIDELOAD;

    return .UNKNOWN;
}
