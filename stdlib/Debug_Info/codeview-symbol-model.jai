// CodeView symbol records (cvinfo.h, SYM_ENUM_e and the records that follow it). Strings are views into the record's own allocation.

// A compile symbol (`COMPILE`): the target CPU, source language, flags and the compiler version.
Codeview_Symbol_Compile :: struct {
    using #as base: Codeview_Symbol = .{ symbol_type = .COMPILE };

    target_cpu: u8;
    language: u8;
    flags: u16;
    compiler_version: string;
}

// A compile symbol (`COMPILE3`): the language, flags, target CPU and the compiler's version numbers
// and name.
Codeview_Symbol_Compile3 :: struct {
    using #as base: Codeview_Symbol = .{ symbol_type = .COMPILE3 };

    language: u8;
    flags1: u8;
    flags2: u8;
    reserved: u8;
    target_cpu: u16;
    fe_version: Version;
    be_version: Version;
    compiler_version: string;

    Version :: struct {
        major: u16;
        minor: u16;
        build: u16;
        qfe: u16;
    }
}

// A procedure symbol: where it lies, how long it is, where its body starts and ends for the
// debugger, its type and its name.
Codeview_Symbol_Procedure :: struct {
    using #as base: Codeview_Symbol;

    parent: u32;
    end: u32;
    next: u32;
    length: u32;
    debug_start_offset: u32;
    debug_end_offset: u32;
    type: Type_Id;
    offset: u32;
    segment_index: u16;
    flags: Flags;
    name: string;

    // Inline sites that sit directly inside this procedure.
    inlinesites: [..] *Codeview_Symbol_Inline_Site;

    Flags :: enum_flags u8 {
        CV_PFLAG_NOFPO :: 0x01;
        CV_PFLAG_INT :: 0x02;
        CV_PFLAG_FAR :: 0x04;
        CV_PFLAG_NEVER :: 0x08;
        CV_PFLAG_NOTREACHED :: 0x10;
        CV_PFLAG_CUST_CALL :: 0x20;
        CV_PFLAG_NOINLINE :: 0x40;
        CV_PFLAG_OPTDBGINFO :: 0x80;
    }
}

// A symbol for a variable at an offset from a register: `off` from `reg`, of type `typind`.
Codeview_Symbol_Regrel :: struct {
    using #as base: Codeview_Symbol;

    off: u32;
    typind: Type_Id;
    reg: u16;
    name: string;
}

// A data symbol: a variable with a `type`, at `offset` in segment `segment_index`.
Codeview_Symbol_Data :: struct {
    using #as base: Codeview_Symbol;

    type: Type_Id;
    offset: u32;
    segment_index: u16;
    name: string;
}

// A build info symbol: `id` names the record that lists how the module was built.
Codeview_Symbol_Buildinfo :: struct {
    using #as base: Codeview_Symbol;

    id: Item_Id #align 2;
}

// The frame of a procedure: the bytes of its frame and of saved registers, where its exception
// handler is, and flags.
Codeview_Symbol_Frame_Proc :: struct {
    using #as base: Codeview_Symbol;

    frame_bytes: u32 #align 2;
    save_regs_bytes: u32 #align 2;
    eh_offset: u32 #align 2;
    eh_section_id: u16 #align 2;
    flags: Flags #align 2;

    Flags :: enum_flags u32 {
        HAS_ALLOCA :: 0x00000001;
        HAS_SET_JMP :: 0x00000002;
        HAS_LONG_JMP :: 0x00000004;
        HAS_INL_ASM :: 0x00000008;
        HAS_EH :: 0x00000010;
        INL_SPEC :: 0x00000020;
        HAS_SEH :: 0x00000040;
        NAKED :: 0x00000080;
        SECURITY_CHECKS :: 0x00000100;
        ASYNC_EH :: 0x00000200;
        GS_NO_STACK_ORDERING :: 0x00000400;
        WAS_INLINED :: 0x00000800;
        GS_CHECK :: 0x00001000;
        SAFE_BUFFERS :: 0x00002000;
        ENCODED_LOCAL_BASE_POINTER_R13 :: 0x0000C000;
        ENCODED_LOCAL_BASE_POINTER_RSP :: 0x00004000;
        ENCODED_LOCAL_BASE_POINTER_RBP :: 0x00008000;
        ENCODED_PARAM_BASE_POINTER_R13 :: 0x00030000;
        ENCODED_PARAM_BASE_POINTER_RSP :: 0x00010000;
        ENCODED_PARAM_BASE_POINTER_RBP :: 0x00020000;
        POGO_ON :: 0x00040000;
        VALID_COUNTS :: 0x00080000;
        OPT_SPEED :: 0x00100000;
        GUARD_CF :: 0x00200000;
        GUARD_CFW :: 0x00400000;
    }
}

// A local variable of a procedure: its `type`, `flags` and `name`.
Codeview_Symbol_Local :: struct {
    using #as base: Codeview_Symbol;

    type: Type_Id;
    flags: Flags;
    name: string;

    Flags :: enum_flags u16 {
        IS_PARAM :: 0x0001;
        ADDR_TAKEN :: 0x0002;
        COMP_GENX :: 0x0004;
        IS_AGGREGATE :: 0x0008;
        IS_AGGREGATED :: 0x0010;
        IS_ALIASED :: 0x0020;
        IS_ALIAS :: 0x0040;
        IS_RET_VALUE :: 0x0080;
        IS_OPTIMIZED_OUT :: 0x0100;
        IS_ENREG_GLOB :: 0x0200;
        IS_ENREG_STAT :: 0x0400;
    }
}

// A code range, `range_bytes` long, that starts `start_offset` bytes into section `start_section`.
Codeview_Address_Range :: struct {
    start_offset: u32;
    start_section: u16;
    range_bytes: u16;
}

// A hole inside an address range; `start_offset` is relative to the range's start.
Codeview_Address_Gap :: struct {
    start_offset: u16;
    range_bytes: u16;
}

// Attributes of an address range of a local variable. `MAYBE` marks a range where the variable may
// not hold its value.
Range_Attribute_Flags :: enum_flags u16 {
    MAYBE :: 1;
}

// Where a local variable lives in a register over an address `range`, except in the `gaps`.
Codeview_Symbol_Defrange_Register :: struct {
    using #as base: Codeview_Symbol;

    register: u16;
    attribute: Range_Attribute_Flags;
    range: Codeview_Address_Range;
    gaps: [] Codeview_Address_Gap;
}

// Where a local variable lives at `frame_pointer_offset` from the frame pointer over an address
// `range`, except in the `gaps`.
Codeview_Symbol_Defrange_Framepointer_Rel :: struct {
    using #as base: Codeview_Symbol;

    frame_pointer_offset: s32;
    range: Codeview_Address_Range;
    gaps: [] Codeview_Address_Gap;
}

// Where a local variable lives at `frame_pointer_offset` from the frame pointer over the whole
// scope of the procedure.
Codeview_Symbol_Defrange_Framepointer_Rel_Full_Scope :: struct {
    using #as base: Codeview_Symbol;

    frame_pointer_offset: s32;
}

// `spilled_udt_member_and_offset_parent` packs a flag in bit 0 and the member offset in bits 4 and up; use `get_spilled_udt_member` and `get_offset_parent`.
Codeview_Symbol_Defrange_Register_Rel :: struct {
    using #as base: Codeview_Symbol;

    base_register: u16;
    spilled_udt_member_and_offset_parent: u16;
    base_pointer_offset: u32;
    range: Codeview_Address_Range;
    gaps: [] Codeview_Address_Gap;
}

// The name of the object file a module was built into, with its `signature`.
Codeview_Symbol_Objname :: struct {
    using #as base: Codeview_Symbol;

    signature: u32;
    name: string;
}

// A block symbol: a nested scope of a procedure with its `parent` and `end` symbols, `length` and
// position.
Codeview_Symbol_Block :: struct {
    using #as base: Codeview_Symbol;

    parent: u32;
    end: u32;
    length: u32;
    offset: u32;
    segment_index: u16;
    name: string;
}

// A numeric leaf: `type` tells which member of `value` holds it.
Numeric_Leaf_Value :: struct {
    type: Type;

    value: union {
        f32: float;
        f64: float64;
        unsigned: u64;
        signed: s64;
    }
}

// A constant symbol: a `name` for a `value` of a `type`.
Codeview_Symbol_Constant :: struct {
    using #as base: Codeview_Symbol;

    type: Type_Id;
    value: Numeric_Leaf_Value;
    name: string;
}

// A using-namespace symbol: `name` is the namespace.
Codeview_Symbol_Unamespace :: struct {
    using #as base: Codeview_Symbol;

    name: string;
}

// A user-defined type symbol: `name` is a name for `type`.
Codeview_Symbol_Udt :: struct {
    using #as base: Codeview_Symbol;

    type: Type_Id;
    name: string;
}

// A list of functions, each with the number of times it was invoked.
Codeview_Symbol_Function_List :: struct {
    using #as base: Codeview_Symbol;

    functions: [] Function;

    Function :: struct {
        func: Type_Id;
        invocation_count: u32;
    }
}

// Opcodes of the compressed annotation stream of an inline site (cvinfo.h, CodeViewInfo::BinaryAnnotationOpcode).
Codeview_Binary_Annotation_Opcode :: enum u8 {
    INVALID :: 0x00;
    CODE_OFFSET :: 0x01;
    CHANGE_CODE_OFFSET_BASE :: 0x02;
    CHANGE_CODE_OFFSET :: 0x03;
    CHANGE_CODE_LENGTH :: 0x04;
    CHANGE_FILE :: 0x05;
    CHANGE_LINE_OFFSET :: 0x06;
    CHANGE_LINE_END_DELTA :: 0x07;
    CHANGE_RANGE_KIND :: 0x08;
    CHANGE_COLUMN_START :: 0x09;
    CHANGE_COLUMN_END_DELTA :: 0x0a;
    CHANGE_CODE_OFFSET_AND_LINE_OFFSET :: 0x0b;
    CHANGE_CODE_LENGTH_AND_CODE_OFFSET :: 0x0c;
    CHANGE_COLUMN_END :: 0x0d;
}

// One decoded annotation: an opcode and up to two operands.
Codeview_Binary_Annotation :: struct {
    opcode: Codeview_Binary_Annotation_Opcode;
    operand1: Operand;
    operand2: Operand;

    Operand :: union {
        unsigned: u32;
        signed: s32;
    }
}

// A function that was inlined: its parent and end offsets, the inlinee's item ID and the annotations that map its code to source lines.
Codeview_Symbol_Inline_Site :: struct {
    using #as base: Codeview_Symbol = .{ symbol_type = .INLINESITE };

    parent: u32;
    end: u32;
    inlinee: Item_Id;
    binary_annotations: [..] Codeview_Binary_Annotation;
    children: [..] *Codeview_Symbol_Inline_Site;
}

// Cursor over a byte range, shared by the type and symbol parsers.
Codeview_Parser_State :: struct {
    data: [] u8;
    offset: s64;
    success: bool;
    verbose: bool;
}

// The state of a parser over a type stream. `types` collects the records read so far.
Codeview_Type_Parser_State :: struct {
    using #as base: Codeview_Parser_State;

    types: [..] *Codeview_Type;
}

// The state of a parser over a symbol stream: the debug `info` it fills in, the procedure it is in
// and the inline sites that are open.
Codeview_Symbol_Parser_State :: struct {
    using #as base: Codeview_Parser_State;

    info: *Codeview_Debug_Info;
    current_procedure: *Codeview_Symbol_Procedure;
    open_inlinesites: [..] *Codeview_Symbol_Inline_Site;
}
