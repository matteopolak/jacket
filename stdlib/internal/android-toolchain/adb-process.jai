#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Returns the devices listed by `adb devices -l`.
//
// With `return_only_ready_devices` only devices in the `.READY` state are kept. The array and its strings are
// in temporary storage. Returns `false` and an empty array when `adb` fails; a malformed list also fails an
// assertion.
Tc_adb_devices :: (return_only_ready_devices := false) -> bool, [] Adb_Device {
    success, output, errors := adb("devices", "-l");

    defer free(output);
    defer free(errors);
    devices: [..] Adb_Device;

    defer array_free(devices);

    if !success return false, .{};

    remaining := copy_temporary_string(output);
    if take_line(*remaining) != "List of devices attached" {
        adb_failure("invalid ADB device list heading");
        return false, .{};
    }

    while remaining.count > 0 {
        line := take_line(*remaining);
        if line.count == 0 continue;

        serial := take_word(*line);
        state := take_word(*line);

        if serial.count == 0 || state.count == 0 {
            adb_failure("ADB device row requires serial and state");
            return false, .{};
        }

        device: Adb_Device;
        device.connection_state = parse_state(state);
        if return_only_ready_devices && device.connection_state != .READY continue;

        device.serial = serial;

        while line.count > 0 {
            item := take_word(*line);
            if starts(item, "product:") {
                device.product_name = after_prefix(item, "product:");
            } else if starts(item, "model:") {
                device.model_name = after_prefix(item, "model:");
            } else if starts(item, "device:") {
                device.device_name = after_prefix(item, "device:");
            } else if starts(item, "transport_id:") {
                number, valid, tail := to_integer(after_prefix(item, "transport_id:"));
                if !valid || tail.count != 0 || number < 0 {
                    adb_failure("invalid ADB device transport ID");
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
starts :: (text: string, prefix: string) -> bool {
    if text.count < prefix.count return false;
    for index: 0..prefix.count - 1 if text[index] != prefix[index] return false;
    return true;
}

take_line :: (remaining: *string) -> string {
    length: s64;
    while length < remaining.count && remaining.data[length] != 10 length += 1;

    result := string.{ length, remaining.data };
    consumed := min(length + 1, remaining.count);

    remaining.data += consumed;
    remaining.count -= consumed;
    if result.count > 0 && result[result.count - 1] == #char "\r" result.count -= 1;

    return result;
}

take_word :: (remaining: *string) -> string {
    while remaining.count > 0 && (remaining.data[0] == 32 || remaining.data[0] == 9 || remaining.data[0] == 13 || remaining.data[0] == 10) {
        remaining.data += 1;
        remaining.count -= 1;
    }

    length: s64;
    while length < remaining.count && remaining.data[length] != 32 && remaining.data[length] != 9 && remaining.data[length] != 13 && remaining.data[length] != 10 length += 1;

    result := string.{ length, remaining.data };

    remaining.data += length;
    remaining.count -= length;

    return result;
}

adb_failure :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}

after_prefix :: (text: string, prefix: string) -> string {
    return .{ text.count - prefix.count, text.data + prefix.count };
}

parse_state :: (word: string) -> Adb_Device.Connection_State {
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
