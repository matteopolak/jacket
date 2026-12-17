// test: only(.WINDOWS) check_only
// Every COM module declares the `IUnknown_QueryInterface`, `IUnknown_AddRef` and `IUnknown_Release` helpers of its
// own interfaces. Imported together, and with `Windows`, each call reaches the helper of its interface's type.
#import "d3d11";
#import "d3d12";
#import "d3d_common";
#import "d3d11_shader";
#import "d3d12_shader";
#import "d3d_compiler";
#import "dxc_compiler";
#import "dxgi";
#import "Windows";

use_each :: (device11: *ID3D11Device, device12: *ID3D12Device, factory: *IDXGIFactory1, blob: *ID3DBlob, reflection: *ID3D11ShaderReflection, compiler: *IDxcCompiler, plain: *IUnknown, iid: *IID, out: **void) {
    IUnknown_AddRef(device11);
    IUnknown_AddRef(device12);
    IUnknown_AddRef(factory);
    IUnknown_AddRef(blob);
    IUnknown_AddRef(reflection);
    IUnknown_AddRef(compiler);
    IUnknown_AddRef(plain);

    IUnknown_QueryInterface(device11, iid, out);
    IUnknown_QueryInterface(device12, iid, out);
    IUnknown_QueryInterface(factory, iid, out);
    IUnknown_QueryInterface(plain, iid, out);

    IUnknown_Release(device11);
    IUnknown_Release(device12);
    IUnknown_Release(factory);
    IUnknown_Release(blob);
    IUnknown_Release(reflection);
    IUnknown_Release(compiler);
    IUnknown_Release(plain);
}

main :: () {}

// Ours: Direct3D binding shared helpers of Jacket
//= exit 0
