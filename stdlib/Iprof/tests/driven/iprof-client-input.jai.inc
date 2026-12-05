// Owned source fragment; compiled/linted with the actual generated context setup.
#import "Basic";

main :: () {
    assert(context._Iprof.IMPORT_MODE == .CLIENT);
    assert(context._Iprof.MANUAL_MODE == Original_Expected_Manual);
    assert(context._Iprof.USE_GRAPHICS == Original_Expected_Graphics);
    assert(context._Iprof.DO_HISTORY == Original_Expected_History);
    #insert context._Iprof.prepend_main;
    assert(context._Iprof.create_report().records.count == 0);
    print("ok\n");
}
