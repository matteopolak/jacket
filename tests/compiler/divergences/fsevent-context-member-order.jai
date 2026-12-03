// FSEventStreamContext keeps the member order of the SDK's struct: `version` first, then `info`, `retain`,
// `release` and `copyDescription`, so a context built in Jai is the layout FSEventStreamCreate reads.

#import "Basic";

#if OS == .MACOS {
    #import "macOS";
}

main :: () {
    #if OS == .MACOS {
        info := type_info(FSEventStreamContext);
        for info.members print("% %\n", it.name, it.offset_in_bytes);

        assert(info.members[0].name == "version");
        assert(info.members[0].offset_in_bytes == 0);
        assert(info.members[4].name == "copyDescription");
        assert(info.members[4].offset_in_bytes == 32);
    }

    print("ok\n");
}
