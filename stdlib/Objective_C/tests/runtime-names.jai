// test: only(.MACOS)
// Ours: the runtime lookups that take a Jai string, beside the C-string ones the SDK declares.
#import "Extensions/Testing";
#import "Objective_C";

runtime_lookups_take_a_jai_string :: () {
    class := objc_getClass("NSObject");

    expect(class != null, "objc_getClass(string)");
    expect(objc_lookUpClass("NSObject") == class, "objc_lookUpClass(string)");
    expect(objc_lookUpClass("JaiNoSuchClass") == null);
    expect(objc_getProtocol("NSObject") != null, "objc_getProtocol(string)");

    made := objc_allocateClassPair(class, "JaiRuntimeNamesTest");

    require(made != null, "objc_allocateClassPair(string)");
    objc_registerClassPair(made);
    expect(objc_lookUpClass("JaiRuntimeNamesTest") == made);
    expect(sel_registerName("init") == sel_getUid("init"));
} @test
