// `Check` exports `do_error_checking`, the callback a metaprogram calls on each message, on every
// platform, and it is the callback of the plugin `get_plugin` returns.
#import "Basic";
Check :: #import "Check";

main :: () {
    callback := Check.do_error_checking;
    plugin := Check.get_plugin();

    assert(callback != null);
    assert(plugin.message == callback);

    // A null plugin checks every message; a null message has nothing to check.
    Check.do_error_checking(null, null);
    print("ok\n");
}
