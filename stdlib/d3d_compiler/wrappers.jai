// Reviewed string overloads deliberately ignore define slices. Native blob
// ownership differs between the copied-memory and direct file interfaces.
// Sources: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:03:34], [@jblow-stream-modern-c, 6:01:00], [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 1:47:23]
D3DCompile :: (shader: string, source_name: string, pDefines: [] string, pInclude: *ID3DInclude, entry_point: string, target: string, Flags1: u32, Flags2: u32) -> bytecode: string, errors: string, HRESULT {
    source := Native_Memory.terminated_copy(source_name);

    defer Native_Memory.release(source);
    entry := Native_Memory.terminated_copy(entry_point);

    defer Native_Memory.release(entry);
    profile := Native_Memory.terminated_copy(target);

    defer Native_Memory.release(profile);
    code: *ID3DBlob;
    diagnostics: *ID3DBlob;
    status := D3DCompile(shader.data, cast(SIZE_T) shader.count, source, null, pInclude, entry, profile, Flags1, Flags2, *code, *diagnostics);

    defer if code Win.IUnknown_Release(cast(*Win.IUnknown) code);
    defer if diagnostics Win.IUnknown_Release(cast(*Win.IUnknown) diagnostics);
    bytecode: string;
    errors: string;

    if code bytecode = Bytes.copy(ID3D10Blob_GetBufferPointer(code), ID3D10Blob_GetBufferSize(code));
    if diagnostics errors = Bytes.copy(ID3D10Blob_GetBufferPointer(diagnostics), ID3D10Blob_GetBufferSize(diagnostics));

    return bytecode, errors, status;
}

// Compiles the HLSL file `file_name` for `target`, starting at `entry_point`.
//
// Returns the bytecode blob, the diagnostics blob and the `HRESULT`. Either blob can be null, and the
// caller releases each non-null blob with `IUnknown_Release`. A `file_name` that cannot be converted to
// UTF-16 gives null blobs and `E_INVALIDARG`.
// Sources: [@jblow-stream-modern-c, 6:01:00]
D3DCompileFromFile :: (file_name: string, pDefines: [] string, pInclude: *ID3DInclude, entry_point: string, target: string, Flags1: u32, Flags2: u32) -> pCode: *ID3DBlob, pErrorMsgs: *ID3DBlob, HRESULT {
    file := Wide.argument(file_name);
    if !file return null, null, cast,trunc(HRESULT) 0x80070057;

    defer Basic.free(file);
    entry := Native_Memory.terminated_copy(entry_point);

    defer Native_Memory.release(entry);
    profile := Native_Memory.terminated_copy(target);

    defer Native_Memory.release(profile);
    code: *ID3DBlob;
    errors: *ID3DBlob;
    status := D3DCompileFromFile(cast(*s16) file, null, pInclude, entry, profile, Flags1, Flags2, *code, *errors);

    return code, errors, status;
}

#scope_file
Win :: #import "internal/bindings/windows-api/com";
Win_Types :: #import "internal/bindings/windows-api/types";

HRESULT :: Win_Types.HRESULT;
SIZE_T :: Win_Types.SIZE_T;

Basic :: #import "Basic";
Bytes :: #import "internal/bindings/shader-bytes";
Wide :: #import "internal/bindings/dxc-wide";
Native_Memory :: #import "internal/bindings/native";
