// Run by tools/bindings/recipe_tests.py for each tested version of the `slang` recipe. Compiles a compute shader to
// SPIR-V, which needs no GPU, and reads its reflection.

#import "Basic";
#import "Extensions/Bindings/Slang";

SHADER :: #string END
RWStructuredBuffer<float> values;

[shader("compute")]
[numthreads(8, 1, 1)]
void computeMain(uint3 thread : SV_DispatchThreadID)
{
    values[thread.x] = values[thread.x] * 2.0;
}
END

check :: (result: SlangResult, diagnostics: *ISlangBlob = null) {
    if result >= 0 return;

    if diagnostics print("%\n", text_of(diagnostics));
    assert(false, "%", formatInt(cast(u32) result, base = 16));
}

text_of :: (blob: *ISlangBlob) -> string {
    text: string;
    text.data = cast(*u8) ISlangBlob_getBufferPointer(blob);
    text.count = xx ISlangBlob_getBufferSize(blob);

    return text;
}

main :: () {
    global: *IGlobalSession;
    check(slang_createGlobalSession(SLANG_API_VERSION, *global));
    defer ISlangUnknown_release(global);

    print("version %\n", to_string(IGlobalSession_getBuildTagString(global)));

    // Loads slang-glslang, which runs spirv-opt on the SPIR-V below.
    check(IGlobalSession_checkPassThroughSupport(global, .SLANG_PASS_THROUGH_GLSLANG));

    target: TargetDesc;
    target.structureSize = size_of(TargetDesc);
    target.format = .SLANG_SPIRV;
    target.profile = IGlobalSession_findProfile(global, "spirv_1_5");

    description: SessionDesc;
    description.structureSize = size_of(SessionDesc);
    description.targets = *target;
    description.targetCount = 1;

    session: *ISession;
    check(IGlobalSession_createSession(global, *description, *session));
    defer ISlangUnknown_release(session);

    diagnostics: *ISlangBlob;

    // The session owns its modules.
    shader := ISession_loadModuleFromSourceString(session, "shader", "shader.slang", SHADER.data, *diagnostics);
    if !shader check(-1, diagnostics);

    entry: *IEntryPoint;
    check(IModule_findEntryPointByName(shader, "computeMain", *entry));
    defer ISlangUnknown_release(entry);

    parts: [2] *IComponentType;
    parts[0] = shader;
    parts[1] = entry;

    composed: *IComponentType;
    check(ISession_createCompositeComponentType(session, parts.data, parts.count, *composed, *diagnostics), diagnostics);
    defer ISlangUnknown_release(composed);

    linked: *IComponentType;
    check(IComponentType_link(composed, *linked, *diagnostics), diagnostics);
    defer ISlangUnknown_release(linked);

    code: *ISlangBlob;
    check(IComponentType_getEntryPointCode(linked, 0, 0, *code, *diagnostics), diagnostics);
    defer ISlangUnknown_release(code);

    size := ISlangBlob_getBufferSize(code);
    assert(size > 20 && size % 4 == 0, "%", size);
    assert((cast(*u32) ISlangBlob_getBufferPointer(code)).* == 0x07230203);

    layout := cast(*SlangReflection) IComponentType_getLayout(linked, 0, *diagnostics);
    assert(layout != null);
    assert(spReflection_getEntryPointCount(layout) == 1);

    point := spReflection_getEntryPointByIndex(layout, 0);
    assert(to_string(spReflectionEntryPoint_getName(point)) == "computeMain");
    assert(spReflectionEntryPoint_getParameterCount(point) == 1);

    name_of :: (parameter: *SlangReflectionVariableLayout) -> string {
        return to_string(spReflectionVariable_GetName(spReflectionVariableLayout_GetVariable(parameter)));
    }

    assert(name_of(spReflectionEntryPoint_getParameterByIndex(point, 0)) == "thread");
    assert(spReflection_GetParameterCount(layout) == 1);
    assert(name_of(spReflection_GetParameterByIndex(layout, 0)) == "values");

    print("ok\n");
}
