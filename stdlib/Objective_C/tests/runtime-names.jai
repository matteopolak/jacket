// test: only(.MACOS)
// Ours: the runtime lookups that take a Jai string, beside the C-string ones the SDK declares.
// The runtime's lookups take a Jai string as well as a C string.
#import "Basic";
#import "Objective_C";

main :: () {
    class := objc_getClass("NSObject");

    assert(class != null, "objc_getClass(string)");
    assert(objc_lookUpClass("NSObject") == class, "objc_lookUpClass(string)");
    assert(objc_lookUpClass("JaiNoSuchClass") == null);
    assert(objc_getProtocol("NSObject") != null, "objc_getProtocol(string)");

    made := objc_allocateClassPair(class, "JaiRuntimeNamesTest");

    assert(made != null, "objc_allocateClassPair(string)");
    objc_registerClassPair(made);
    assert(objc_lookUpClass("JaiRuntimeNamesTest") == made);
    assert(sel_registerName("init") == sel_getUid("init"));
}
