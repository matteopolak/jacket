M :: #import "MojoShader";

libc :: #library,system "c";

#import "internal/libc";

abort :: c_abort;

check :: (value: bool) {
    if !value abort();
}

probe :: #library "abi_probe";
check_size :: (which: s32) -> u64 #foreign probe "binding_size";
vendor_version :: () -> s32 #foreign probe "binding_mojoshader_version_constant";

main :: () {
    check(M.MOJOSHADER_version() == vendor_version());
    check(M.MOJOSHADER_changeset() != null);
    check(M.MOJOSHADER_maxShaderModel("glsl") >= 2);
    check(size_of(M.MOJOSHADER_uniform) == check_size(14));
    check(size_of(M.MOJOSHADER_constant) == check_size(15));
    check(size_of(M.MOJOSHADER_parseData) == check_size(16));
    // ps_2_0: mov oC0, c0
    bytecode := u32.[0xFFFF0200, 0x02000001, 0x800F0800, 0xA0E40000, 0x0000FFFF];
    parsed := M.MOJOSHADER_parse("glsl", "main", cast(*u8) bytecode.data, cast(u32) (bytecode.count * 4),
                                null, 0, null, 0, null, null, null);

    check(parsed != null && parsed.error_count == 0 && parsed.output_len > 0);
    M.MOJOSHADER_freeParseData(parsed);
}
