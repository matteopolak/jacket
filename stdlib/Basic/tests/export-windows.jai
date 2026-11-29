// test: only(.WINDOWS) native_only
#import "Basic";

// A `#program_export` whose name is not ASCII must link and land in the export table under its
// UTF-8 bytes, with either Microsoft linker.
#if OS == .WINDOWS {
    #program_export "export_ж_é"
    exported :: () -> s32 #c_call {
        return 23;
    }

    kernel32 :: #system_library "kernel32";
    GetModuleHandleA :: (name: *u8) -> *void #foreign kernel32;
    GetProcAddress :: (module: *void, name: *u8) -> *void #foreign kernel32;

    main :: () {
        name := "export_ж_é";
        address := GetProcAddress(GetModuleHandleA(null), temp_c_string(name));

        assert(address != null, "% is not in the export table", name);

        call := cast(#type () -> s32 #c_call) address;

        assert(call() == 23, "the export is not the procedure");
        print("ok\n");
    }
} else {
    main :: () {
        print("ok\n");
    }
}
