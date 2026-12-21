// Runtime-measured declaration text. This does not promise stable ivar layout.
create :: (class_name: string, framework_name: string) -> string {
    path := Basic.sprint("/System/Library/Frameworks/%.framework/%", framework_name, framework_name);

    defer release_string(path);
    terminated_path := Native_Memory.terminated_copy(path);

    defer Native_Memory.release(terminated_path);
    handle := open_library(terminated_path, 5); // Darwin RTLD_LAZY | RTLD_LOCAL.

    Encoding.require(handle != null, "Objective-C member stub framework could not be loaded");
    defer Encoding.require(close_library(handle) == 0, "Objective-C member stub framework close failed");
    name := Native_Memory.terminated_copy(class_name);

    defer Native_Memory.release(name);
    class := lookup_class(name);

    Encoding.require(class != null, "Objective-C member stub class is unavailable");
    parent := superclass(class);

    Encoding.require(parent != null, "Objective-C member stub superclass is unavailable");
    size := instance_size(class);
    base_size := instance_size(parent);

    Encoding.require(size >= base_size, "Objective-C class instance size is smaller than its superclass");
    lower := Strings.to_lower_copy(class_name);

    defer release_string(lower);

    return Basic.sprint("_%_data: [%] u8; // % bytes beyond superclass (% - %).", lower, size - base_size, size - base_size, size, base_size);
}

#scope_file
Basic :: #import "Basic";
Strings :: #import "String";
Encoding :: #import "internal/bindings/objc-encoding";
Native_Memory :: #import "internal/bindings/native";

Dynamic_Loading :: #import "internal/bindings/posix/dynamic-loading";

open_library :: Dynamic_Loading.dlopen;
close_library :: Dynamic_Loading.dlclose;

Objc :: #import "internal/objc-runtime";

lookup_class :: Objc.objc_lookUpClass;
superclass :: Objc.class_getSuperclass;
instance_size :: Objc.class_getInstanceSize;

release_string :: (value: string) {
    if value.data context.allocator.proc(.FREE, 0, value.count, value.data, context.allocator.data);
}
