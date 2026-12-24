// Run by tools/bindings/recipe_tests.py for each tested version of the `dxc` recipe.
// Compiles a shader with the installed dxcompiler.dll. A Windows machine need not have one: there only the declarations
// are checked, and the output says so.

#import "Basic";
#import "Extensions/Bindings/Dxc";
#import "Windows";
#import "Windows_Utf8";

#assert size_of(DxcBuffer) == 24;

SHADER :: "[numthreads(8, 1, 1)] void main(uint3 id : SV_DispatchThreadID) { }";

check :: (result: HRESULT) {
    assert(result >= 0, "%", formatInt(result, base = 16));
}

main :: () {
    assert(IDxcUtils_UID.Data1 == 0x4605c4cb && IDxcUtils_UID.Data4[7] == 0x7f);
    assert(CLSID_DxcUtils == CLSID_DxcLibrary);

    dll := LoadLibraryA("dxcompiler.dll");

    if !dll {
        print("no dxcompiler.dll on this machine: only the declarations are checked\nok\n");
        return;
    }

    create := cast(DxcCreateInstanceProc) GetProcAddress(dll, "DxcCreateInstance");

    assert(create != null);

    compiler_class := CLSID_DxcCompiler;
    compiler_id := IDxcCompiler3_UID;
    result_id := IDxcResult_UID;
    compiler: *IDxcCompiler3;
    result: *IDxcResult;
    status: HRESULT;

    check(create(*compiler_class, *compiler_id, cast(**void) *compiler));

    source := DxcBuffer.{ Ptr = SHADER.data, Size = SHADER.count, Encoding = 65001 };
    profile := string.["-T", "cs_6_0"];
    arguments: [2] *u16;

    for profile arguments[it_index] = utf8_to_wide_new(it);

    check(IDxcCompiler3_Compile(compiler, *source, arguments.data, arguments.count, null, *result_id, cast(**void) *result));
    check(IDxcOperationResult_GetStatus(result, *status));
    check(status);
    print("ok\n");
}
