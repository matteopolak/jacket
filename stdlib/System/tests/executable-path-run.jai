// test: skip_on(.WASM, reason = "needs the System module, which has no wasm target")
// get_path_of_running_executable works in #run, where it is the compiler's own path.
S :: #import "System";

PATH :: #run S.get_path_of_running_executable();

using #import "Basic";

main :: () {
    assert(PATH.count > 0);
    print("ok\n");
}

//= stdout
//| ok
