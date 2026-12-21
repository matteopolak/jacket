// test: only(.MACOS)
// Ours: the runtime lookups that take a Jai string, beside the C-string ones the SDK declares.
// The runtime's lookups take a Jai string as well as a C string.
#import "Basic";
#import "Objective_C";

main :: () {
    class := objc_getClass("NSObject");

    print("getClass: %\n", class != null);
    print("lookUpClass: %\n", objc_lookUpClass("NSObject") == class);
    print("lookUpClass of a missing class: %\n", objc_lookUpClass("JaiNoSuchClass") == null);
    print("getProtocol: %\n", objc_getProtocol("NSObject") != null);

    made := objc_allocateClassPair(class, "JaiRuntimeNamesTest");

    print("allocateClassPair: %\n", made != null);
    objc_registerClassPair(made);
    print("registered class found: %\n", objc_lookUpClass("JaiRuntimeNamesTest") == made);
    print("selectors agree: %\n", sel_registerName("init") == sel_getUid("init"));
}

//= stdout
//| getClass: true
//| lookUpClass: true
//| lookUpClass of a missing class: true
//| getProtocol: true
//| allocateClassPair: true
//| registered class found: true
//| selectors agree: true
