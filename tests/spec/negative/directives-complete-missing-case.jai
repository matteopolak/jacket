#import "Basic";

Platform :: enum {
    WINDOWS;
    LINUX;
    MACOS;
}

code :: (p: Platform) -> int {
    if #complete p == {
        case .WINDOWS; return 1;
        case .LINUX; return 2;
    }

    return 0;
}

main :: () {
    print("%\n", code(.MACOS));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#complete switch on Platform has no case for .MACOS"
