// A procedure named as a value is the declaration of the module that names it, not an import of
// the same name and signature, as a call to it would pick.
#import "Basic";
#import "Own_Value_Source";

Functions :: struct {
    destroy: (Handle) -> s64;
}

functions :: () -> Functions {
    return .{ destroy = destroy };
}

destroy :: (handle: Handle) -> s64 {
    return 2;
}

main :: () {
    assert(functions().destroy(1) == 2);
    assert(destroy(1) == 2);
    print("ok\n");
}
