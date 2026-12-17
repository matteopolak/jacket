// `Check` exports `do_error_checking`, the callback a metaprogram calls on each message, on every
// platform, and it is the callback of the plugin `get_plugin` returns. The program checks this at
// compile time, so the executable holds none of the plugin and needs none of its native libraries.
#import "Basic";
Check :: #import "Check";

check_exports :: () {
    callback := Check.do_error_checking;
    plugin := Check.get_plugin();

    assert(callback != null);
    assert(plugin.message == callback);

    // A null plugin checks every message; a null message has nothing to check.
    Check.do_error_checking(null, null);
}

#run check_exports();

main :: () {
    print("ok\n");
}
// Ours: the Check plugin's exports
