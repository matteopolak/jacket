// test: only(.WINDOWS) native_only
#import "Basic";

// A `#program_export` whose name is not ASCII must link and land in the export table under its
// UTF-8 bytes, with either Microsoft linker.
#if OS == .WINDOWS {
    #program_export "export_ж_é"
    exported :: () -> s32 #c_call {
        return 23;
    }

    W :: #import "Windows";

    main :: () {
        name := "export_ж_é";
        address := W.GetProcAddress(W.GetModuleHandleA(null), temp_c_string(name));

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

// Ours: Windows platform glue (Win32 calls and console, not Jai behaviour)
//= stdout
//| ok
