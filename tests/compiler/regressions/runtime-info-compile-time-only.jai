// Only compile-time code reads the runtime information, so the native program has none of it.
#import "Basic";
#import "Compiler";

#run {
    info := get_runtime_info();
    assert(info.type_table.count > 0 && info.global_data_info != null);
}

main :: () {
    print("ok\n");
}

// Ours: jaic's native output
//= stdout
//| ok
