// test: skip_on(.WASM, reason = "links a native C library that has no wasm build")
// MojoShader against the pinned library (tools/native_libs/build_native_libs.py): Direct3D shader bytecode in,
// GLSL and ARB assembly out, no graphics context. Checks the library identifies itself, a
// hand-written pixel shader token stream translates, and bad input is reported as errors, not a crash.
#import "Basic";
#import "String";
#import "MojoShader";

// ps_2_0: mov oC0, c0 (the version token, the instruction, its destination and source, END).
BYTECODE :: u32.[0xFFFF0200, 0x02000001, 0x800F0800, 0xA0E40000, 0x0000FFFF];

output_of :: (data: *MOJOSHADER_parseData) -> string {
    return string.{ data.output_len, data.output };
}

first_error :: (count: s32, errors: *MOJOSHADER_error) -> string {
    if count == 0 return "";
    return to_string(errors[0].error);
}

main :: () {
    assert(MOJOSHADER_version() == -1 || MOJOSHADER_version() > 0, "version %", MOJOSHADER_version());
    assert(starts_with(to_string(MOJOSHADER_changeset()), "git-"), "changeset '%'", to_string(MOJOSHADER_changeset()));
    assert(MOJOSHADER_maxShaderModel("glsl") >= 2, "glsl shader model %", MOJOSHADER_maxShaderModel("glsl"));

    // Hand-written bytecode, translated to GLSL and to ARB assembly.
    bytes := cast(*u8) BYTECODE.data;
    size := cast(u32) (BYTECODE.count * 4);

    for profile: string.["glsl", "glsl120", "arb1"] {
        data := MOJOSHADER_parse(temp_c_string(profile), null, bytes, size, null, 0, null, 0, null, null, null);

        assert(data.error_count == 0, "% parse: %", profile, first_error(data.error_count, data.errors));
        assert(data.shader_type == .MOJOSHADER_TYPE_PIXEL, "% shader type %", profile, data.shader_type);
        assert(data.major_ver == 2 && data.minor_ver == 0, "% model %.%", profile, data.major_ver, data.minor_ver);
        assert(data.output_len > 0, "% produced no code", profile);
        text := output_of(data);

        if profile == "arb1" {
            assert(contains(text, "!!ARBfp1.0"), "ARB program:\n%", text);
        } else {
            assert(contains(text, "void main()"), "GLSL program:\n%", text);
            assert(contains(text, "gl_FragData[0]") || contains(text, "gl_FragColor"), "GLSL writes the colour:\n%", text);
        }

        MOJOSHADER_freeParseData(data);
    }

    // Bytes that are no shader are reported, not fatal.
    junk := u32.[1, 2, 3, 4];
    nonsense := MOJOSHADER_parse("glsl", null, cast(*u8) junk.data, 16, null, 0, null, 0, null, null, null);

    assert(nonsense.error_count > 0, "junk bytecode was accepted");
    MOJOSHADER_freeParseData(nonsense);
    print("mojoshader ok\n");
}

// Ours: MojoShader binding checked against the pinned library
//= exit 0
