// test: only(.LINUX,.MACOS) compile_fail
// Reviewed linux_build requires a Windows host, even when targeting Windows.
L :: #import "linux_build";

main :: () {
    p := L.get_plugin();
    if p p.shutdown(p);
}

//= stderr
//| $STDLIB/linux_build/module.jai:12:9: error[static-assert]: #assert failed: `WINDOWS_HOST` is false
//|     #assert WINDOWS_HOST;
//|             ^^^^^^^^^^^^
//|
