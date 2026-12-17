// test: only(.WINDOWS)
#import "Basic";
W :: #import "Windows";

// The thread context is the target CPU's own record, with its own constants.
#if CPU == .ARM64 {
    #assert size_of(W.CONTEXT) == 912;
    #assert align_of(W.CONTEXT) == 16;
    #assert offset_of(W.CONTEXT, "ContextFlags") == 0;
    #assert offset_of(W.CONTEXT, "Cpsr") == 4;
    #assert offset_of(W.CONTEXT, "X0") == 8;
    #assert offset_of(W.CONTEXT, "X") == 8;
    #assert offset_of(W.CONTEXT, "Fp") == 240;
    #assert offset_of(W.CONTEXT, "Lr") == 248;
    #assert offset_of(W.CONTEXT, "Sp") == 256;
    #assert offset_of(W.CONTEXT, "Pc") == 264;
    #assert offset_of(W.CONTEXT, "V") == 272;
    #assert offset_of(W.CONTEXT, "Fpcr") == 784;
    #assert W.CONTEXT_CONTROL == W.CONTEXT_ARM64_CONTROL;
} else {
    #assert size_of(W.CONTEXT) == 1232;
    #assert align_of(W.CONTEXT) == 16;
    #assert offset_of(W.CONTEXT, "ContextFlags") == 48;
    #assert offset_of(W.CONTEXT, "Rsp") == 152;
    #assert offset_of(W.CONTEXT, "Rbp") == 160;
    #assert offset_of(W.CONTEXT, "Rip") == 248;
    #assert offset_of(W.CONTEXT, "FltSave") == 256;
    #assert offset_of(W.CONTEXT, "VectorRegister") == 768;
    #assert W.CONTEXT_CONTROL == W.CONTEXT_AMD64 | 1;
}

main :: () {
    context_record: W.CONTEXT;
    context_record.ContextFlags = xx W.CONTEXT_CONTROL;
    assert(context_record.ContextFlags == xx W.CONTEXT_CONTROL);
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0
