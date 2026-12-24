// test: only(.LINUX,.MACOS)
// Real Jai-to-C++ calls, with native header ABI checks before constructors.
G :: #import "ImGui";

probe :: #library,system "imgui_abi_probe";
native_size :: (record: u32) -> u64 #foreign probe "binding_imgui_size";
native_offset :: (field: u32) -> u64 #foreign probe "binding_imgui_offset";
libc :: #library,system "c";

#import "internal/libc";

abort :: c_abort;

check :: (value: bool) {
    if !value abort();
}

main :: () {
    check(size_of(G.TextFilter) == native_size(0));
    check(size_of(G.ImVector(G.TextFilterItem)) == native_size(1));
    check(offset_of(G.TextFilter, "InputBuf") == native_offset(0));
    check(offset_of(G.TextFilter, "_CountExclude") == native_offset(1));
    check(offset_of(G.TextFilter, "_Items") == native_offset(2));
    check(offset_of(G.ImVector(G.TextFilterItem), "Data") == native_offset(3));
    context_ := G.CreateContext();

    check(context_ != null);
    defer G.DestroyContext(context_);
    source, empty: G.TextFilter;

    G.TextFilter.Constructor(*source, "one,two,three");
    G.TextFilter.Constructor(*empty, "");
    defer G.MemFree(source._Items.Data);
    defer G.MemFree(empty._Items.Data);
    // The constructors are the SDK's own, so the items come from the native parser.
    check(source._Items.Size == 3);
    check(empty._Items.Size == 0);
    check(G.TextFilter.PassFilter(*source, "two"));
    check(!G.TextFilter.PassFilter(*source, "four"));
}

// Ours: checks the layouts of our ImGui module

//= exit 0
