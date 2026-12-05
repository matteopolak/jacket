// DWARF records: parsed compilation units, line tables and call frame entries (DWARF 5 standard, sections 3, 6.2 and 6.4, and the `.eh_frame` conventions of the Linux Standard Base). Strings are views into the section they were read from unless noted.

// The debug information of a program in DWARF form: its compilation units.
// Sources: [@jblow-stream-2021-03-24-making-gains-2, 4:57:25], [@jblow-2020-11-30-making-big-change-without-breaking-program, 0:16:04]
Debug_Info :: struct {
    compilation_units: [..] Compilation_Unit;
}

// One compilation unit: the producer, source language and name, the range of code it covers, and
// what it declares.
Compilation_Unit :: struct {
    producer: string;
    language: Dwarf_Language;
    name: string;
    statement_list: u64;
    low_pc: u64;
    high_pc: u64;
    types: [..] Debug_Type;
    line_info: Line_Info;
    subprograms: Bucket_Array(Subprogram, 32);
    globals: [..] Declaration;
}

// A type entry of a compilation unit; `offset` is its position in the unit, which other entries use to refer to it.
Debug_Type :: struct {
    offset: s64;
    tag: Dwarf_Tag;
    name: string;
    size: u64;
    base_type: Dwarf_Base_Type;
}

// A procedure: its name and linkage name, where it is declared, its type and the range of code it
// covers.
Subprogram :: struct {
    name: string;
    linkage_name: string;
    external: bool;
    decl_file_id: Dwarf_File_Id;
    decl_line: u32;
    type_id: u32;
    is_main: bool;
    calling_convention: u8;
    low_pc: u64;
    high_pc: u64;
    all_blocks: Bucket_Array(Lexical_Block, 8);
    root_block: *Lexical_Block;
}

// A parameter or variable.
Declaration :: struct {
    tag: Dwarf_Tag;
    name: string;
    decl_file_id: Dwarf_File_Id;
    decl_line: u32;
    type_id: u32;
    kind: enum {
        PARAMETER;
        VARIABLE;
    };
}

// A lexical block: a range of code with the declarations made in it and the blocks nested in it.
// Sources: [@jblow-stream-2021-03-24-bugsnax, 2:23:01], [@jblow-stream-2021-03-22-making-gains, 4:51:32]
Lexical_Block :: struct {
    low_pc: u64;
    high_pc: u64;
    declarations: [..] Declaration;
    children: [..] *Lexical_Block;
}

// Index into the file table of a line number program.
Dwarf_File_Id :: #type,isa u32;

// An entry of the file table of a line number program: the `path` and the index of its directory.
File_Info :: struct {
    dir_id: u64;
    path: string;
}

// One row of the line number matrix.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:08:51]
Line_Mapping :: struct {
    file_id: Dwarf_File_Id;
    line: u32;
    column: u32;
    is_end: bool;
    flags: Flags;

    Flags :: enum_flags {
        STATEMENT;
        BASIC_BLOCK;
        PROLOGUE_END;
        EPILOGUE_BEGIN;
    }
}

// A run of rows: `addresses[i]` is the address of `mappings[i]`.
Line_Info_Sequence :: struct {
    addresses: [..] u64;
    mappings: [..] Line_Mapping;
}

// A line number program: the directories and files it names, and the sequences of line rows.
Line_Info :: struct {
    dirs: [..] string;
    files: [..] File_Info;
    sequences: [..] Line_Info_Sequence;
}

// A call frame instruction with its decoded operands.
Call_Frame_Address_Instruction :: struct {
    type: Call_Frame_Address_Instruction_Type;
    arg1: Argument;
    arg2: Argument;

    Argument :: union {
        uvalue: u64;
        svalue: s64;
    }
}

// A common information entry of `.eh_frame`; `offset` is its position in the section.
Frame_Common_Information_Entry :: struct {
    length: u64;
    id: u32;
    version: u8;
    augmentation: string;
    eh_data: u64;
    code_alignment_factor: u64;
    data_alignment_factor: s64;
    return_address_register: u64;
    augmentation_data: [] u8;
    initial_instructions: [] Call_Frame_Address_Instruction;
    offset: u64;
}

// A frame description entry of `.eh_frame`; `cie_offset` is the section offset of its CIE.
Frame_Description_Entry :: struct {
    length: u64;
    cie_offset: u64;
    pc_begin: u64;
    pc_range: u64;
    augmentation_data: [] u8;
    instructions: [] Call_Frame_Address_Instruction;
}

#scope_file
#import "Bucket_Array";

#scope_export

// Attribute names (DWARF 5, table 7.5), followed by the vendor ranges.
Dwarf_Attribute_Type :: enum u64 {
    SIBLING :: 0x01;
    LOCATION :: 0x02;
    NAME :: 0x03;
    ORDERING :: 0x09;
    BYTE_SIZE :: 0x0b;
    BIT_OFFSET :: 0x0c;
    BIT_SIZE :: 0x0d;
    STMT_LIST :: 0x10;
    LOW_PC :: 0x11;
    HIGH_PC :: 0x12;
    LANGUAGE :: 0x13;
    DISCR :: 0x15;
    DISCR_VALUE :: 0x16;
    VISIBILITY :: 0x17;
    IMPORT :: 0x18;
    STRING_LENGTH :: 0x19;
    COMMON_REFERENCE :: 0x1a;
    COMP_DIR :: 0x1b;
    CONST_VALUE :: 0x1c;
    CONTAINING_TYPE :: 0x1d;
    DEFAULT_VALUE :: 0x1e;
    INLINE :: 0x20;
    IS_OPTIONAL :: 0x21;
    LOWER_BOUND :: 0x22;
    PRODUCER :: 0x25;
    PROTOTYPED :: 0x27;
    RETURN_ADDR :: 0x2a;
    START_SCOPE :: 0x2c;
    BIT_STRIDE :: 0x2e;
    UPPER_BOUND :: 0x2f;
    ABSTRACT_ORIGIN :: 0x31;
    ACCESSIBILITY :: 0x32;
    ADDRESS_CLASS :: 0x33;
    ARTIFICIAL :: 0x34;
    BASE_TYPES :: 0x35;
    CALLING_CONVENTION :: 0x36;
    COUNT :: 0x37;
    DATA_MEMBER_LOCATION :: 0x38;
    DECL_COLUMN :: 0x39;
    DECL_FILE :: 0x3a;
    DECL_LINE :: 0x3b;
    DECLARATION :: 0x3c;
    DISCR_LIST :: 0x3d;
    ENCODING :: 0x3e;
    EXTERNAL :: 0x3f;
    FRAME_BASE :: 0x40;
    FRIEND :: 0x41;
    IDENTIFIER_CASE :: 0x42;
    MACRO_INFO :: 0x43;
    NAMELIST_ITEM :: 0x44;
    PRIORITY :: 0x45;
    SEGMENT :: 0x46;
    SPECIFICATION :: 0x47;
    STATIC_LINK :: 0x48;
    TYPE :: 0x49;
    USE_LOCATION :: 0x4a;
    VARIABLE_PARAMETER :: 0x4b;
    VIRTUALITY :: 0x4c;
    VTABLE_ELEM_LOCATION :: 0x4d;
    ALLOCATED :: 0x4e;
    ASSOCIATED :: 0x4f;
    DATA_LOCATION :: 0x50;
    BYTE_STRIDE :: 0x51;
    ENTRY_PC :: 0x52;
    USE_UTF8 :: 0x53;
    EXTENSION :: 0x54;
    RANGES :: 0x55;
    TRAMPOLINE :: 0x56;
    CALL_COLUMN :: 0x57;
    CALL_FILE :: 0x58;
    CALL_LINE :: 0x59;
    DESCRIPTION :: 0x5a;
    BINARY_SCALE :: 0x5b;
    DECIMAL_SCALE :: 0x5c;
    SMALL :: 0x5d;
    DECIMAL_SIGN :: 0x5e;
    DIGIT_COUNT :: 0x5f;
    PICTURE_STRING :: 0x60;
    MUTABLE :: 0x61;
    THREADS_SCALED :: 0x62;
    EXPLICIT :: 0x63;
    OBJECT_POINTER :: 0x64;
    ENDIANITY :: 0x65;
    ELEMENTAL :: 0x66;
    PURE :: 0x67;
    RECURSIVE :: 0x68;
    SIGNATURE :: 0x69;
    MAIN_SUBPROGRAM :: 0x6a;
    DATA_BIT_OFFSET :: 0x6b;
    CONST_EXPR :: 0x6c;
    ENUM_CLASS :: 0x6d;
    LINKAGE_NAME :: 0x6e;
    STRING_LENGTH_BIT_SIZE :: 0x6f;
    STRING_LENGTH_BYTE_SIZE :: 0x70;
    RANK :: 0x71;
    STR_OFFSETS_BASE :: 0x72;
    ADDR_BASE :: 0x73;
    RNGLISTS_BASE :: 0x74;
    DWO_ID :: 0x75;
    DWO_NAME :: 0x76;
    REFERENCE :: 0x77;
    RVALUE_REFERENCE :: 0x78;
    MACROS :: 0x79;
    CALL_ALL_CALLS :: 0x7a;
    CALL_ALL_SOURCE_CALLS :: 0x7b;
    CALL_ALL_TAIL_CALLS :: 0x7c;
    CALL_RETURN_PC :: 0x7d;
    CALL_VALUE :: 0x7e;
    CALL_ORIGIN :: 0x7f;
    CALL_PARAMETER :: 0x80;
    CALL_PC :: 0x81;
    CALL_TAIL_CALL :: 0x82;
    CALL_TARGET :: 0x83;
    CALL_TARGET_CLOBBERED :: 0x84;
    CALL_DATA_LOCATION :: 0x85;
    CALL_DATA_VALUE :: 0x86;
    NORETURN :: 0x87;
    ALIGNMENT :: 0x88;
    EXPORT_SYMBOLS :: 0x89;
    DELETED :: 0x8a;
    DEFAULTED :: 0x8b;
    LOCLISTS_BASE :: 0x8c;
    MIPS_LOOP_BEGIN :: 0x2002;
    MIPS_TAIL_LOOP_BEGIN :: 0x2003;
    MIPS_EPILOG_BEGIN :: 0x2004;
    MIPS_LOOP_UNROLL_FACTOR :: 0x2005;
    MIPS_SOFTWARE_PIPELINE_DEPTH :: 0x2006;
    MIPS_LINKAGE_NAME :: 0x2007;
    MIPS_STRIDE :: 0x2008;
    MIPS_ABSTRACT_NAME :: 0x2009;
    MIPS_CLONE_ORIGIN :: 0x200a;
    MIPS_HAS_INLINES :: 0x200b;
    MIPS_STRIDE_BYTE :: 0x200c;
    MIPS_STRIDE_ELEM :: 0x200d;
    MIPS_PTR_DOPETYPE :: 0x200e;
    MIPS_ALLOCATABLE_DOPETYPE :: 0x200f;
    MIPS_ASSUMED_SHAPE_DOPETYPE :: 0x2010;
    MIPS_ASSUMED_SIZE :: 0x2011;
    SF_NAMES :: 0x2101;
    SRC_INFO :: 0x2102;
    MAC_INFO :: 0x2103;
    SRC_COORDS :: 0x2104;
    BODY_BEGIN :: 0x2105;
    BODY_END :: 0x2106;
    GNU_VECTOR :: 0x2107;
    GNU_TEMPLATE_NAME :: 0x2110;
    GNU_ODR_SIGNATURE :: 0x210f;
    GNU_CALL_SITE_VALUE :: 0x2111;
    GNU_CALL_SITE_DATA_VALUE :: 0x2112;
    GNU_CALL_SITE_TARGET :: 0x2113;
    GNU_CALL_SITE_TARGET_CLOBBERED :: 0x2114;
    GNU_TAIL_CALL :: 0x2115;
    GNU_ALL_TAIL_CALL_SITES :: 0x2116;
    GNU_ALL_CALL_SITES :: 0x2117;
    GNU_ALL_SOURCE_CALL_SITES :: 0x2118;
    GNU_MACROS :: 0x2119;
    GNU_DWO_NAME :: 0x2130;
    GNU_DWO_ID :: 0x2131;
    GNU_RANGES_BASE :: 0x2132;
    GNU_ADDR_BASE :: 0x2133;
    GNU_PUBNAMES :: 0x2134;
    GNU_PUBTYPES :: 0x2135;
    GNU_DISCRIMINATOR :: 0x2136;
    BORLAND_PROPERTY_READ :: 0x3b11;
    BORLAND_PROPERTY_WRITE :: 0x3b12;
    BORLAND_PROPERTY_IMPLEMENTS :: 0x3b13;
    BORLAND_PROPERTY_INDEX :: 0x3b14;
    BORLAND_PROPERTY_DEFAULT :: 0x3b15;
    BORLAND_DELPHI_UNIT :: 0x3b20;
    BORLAND_DELPHI_CLASS :: 0x3b21;
    BORLAND_DELPHI_RECORD :: 0x3b22;
    BORLAND_DELPHI_METACLASS :: 0x3b23;
    BORLAND_DELPHI_CONSTRUCTOR :: 0x3b24;
    BORLAND_DELPHI_DESTRUCTOR :: 0x3b25;
    BORLAND_DELPHI_ANONYMOUS_METHOD :: 0x3b26;
    BORLAND_DELPHI_INTERFACE :: 0x3b27;
    BORLAND_DELPHI_ABI :: 0x3b28;
    BORLAND_DELPHI_RETURN :: 0x3b29;
    BORLAND_DELPHI_FRAMEPTR :: 0x3b30;
    BORLAND_CLOSURE :: 0x3b31;
    LLVM_INCLUDE_PATH :: 0x3e00;
    LLVM_CONFIG_MACROS :: 0x3e01;
    LLVM_ISYSROOT :: 0x3e02;
    LLVM_TAG_OFFSET :: 0x3e03;
    APPLE_OPTIMIZED :: 0x3fe1;
    APPLE_FLAGS :: 0x3fe2;
    APPLE_ISA :: 0x3fe3;
    APPLE_BLOCK :: 0x3fe4;
    APPLE_MAJOR_RUNTIME_VERS :: 0x3fe5;
    APPLE_RUNTIME_CLASS :: 0x3fe6;
    APPLE_OMIT_FRAME_PTR :: 0x3fe7;
    APPLE_PROPERTY_NAME :: 0x3fe8;
    APPLE_PROPERTY_GETTER :: 0x3fe9;
    APPLE_PROPERTY_SETTER :: 0x3fea;
    APPLE_PROPERTY_ATTRIBUTE :: 0x3feb;
    APPLE_OBJC_COMPLETE_TYPE :: 0x3fec;
    APPLE_PROPERTY :: 0x3fed;
    APPLE_SDK :: 0x3fef;
}

// Attribute forms (DWARF 5, table 7.6), followed by the GNU forms.
Dwarf_Attribute_Format :: enum {
    ADDR :: 0x01;
    BLOCK2 :: 0x03;
    BLOCK4 :: 0x04;
    DATA2 :: 0x05;
    DATA4 :: 0x06;
    DATA8 :: 0x07;
    STRING :: 0x08;
    BLOCK :: 0x09;
    BLOCK1 :: 0x0a;
    DATA1 :: 0x0b;
    FLAG :: 0x0c;
    SDATA :: 0x0d;
    STRP :: 0x0e;
    UDATA :: 0x0f;
    REF_ADDR :: 0x10;
    REF1 :: 0x11;
    REF2 :: 0x12;
    REF4 :: 0x13;
    REF8 :: 0x14;
    REF_UDATA :: 0x15;
    INDIRECT :: 0x16;
    SEC_OFFSET :: 0x17;
    EXPRLOC :: 0x18;
    FLAG_PRESENT :: 0x19;
    REF_SIG8 :: 0x20;
    STRX :: 0x1a;
    ADDRX :: 0x1b;
    REF_SUP4 :: 0x1c;
    STRP_SUP :: 0x1d;
    DATA16 :: 0x1e;
    LINE_STRP :: 0x1f;
    IMPLICIT_CONST :: 0x21;
    LOCLISTX :: 0x22;
    RNGLISTX :: 0x23;
    REF_SUP8 :: 0x24;
    STRX1 :: 0x25;
    STRX2 :: 0x26;
    STRX3 :: 0x27;
    STRX4 :: 0x28;
    ADDRX1 :: 0x29;
    ADDRX2 :: 0x2a;
    ADDRX3 :: 0x2b;
    ADDRX4 :: 0x2c;
    GNU_ADDR_INDEX :: 0x1f01;
    GNU_STR_INDEX :: 0x1f02;
    GNU_REF_ALT :: 0x1f20;
    GNU_STRP_ALT :: 0x1f21;
}

// Call frame instruction opcodes (DWARF 5, table 7.29). `ADVANCE_LOC`, `OFFSET` and `RESTORE` carry an operand in the low six bits of the opcode byte.
Call_Frame_Address_Instruction_Type :: enum u8 {
    ADVANCE_LOC :: 0x40;
    OFFSET :: 0x80;
    RESTORE :: 0xC0;
    NOP :: 0x00;
    SET_LOC :: 0x01;
    ADVANCE_LOC1 :: 0x02;
    ADVANCE_LOC2 :: 0x03;
    ADVANCE_LOC4 :: 0x04;
    OFFSET_EXTENDED :: 0x05;
    RESTORE_EXTENDED :: 0x06;
    UNDEFINED :: 0x07;
    SAME_VALUE :: 0x08;
    REGISTER :: 0x09;
    REMEMBER_STATE :: 0x0a;
    RESTORE_STATE :: 0x0b;
    DEF_CFA :: 0x0c;
    DEF_CFA_REGISTER :: 0x0d;
    DEF_CFA_OFFSET :: 0x0e;
    DEF_CFA_EXPRESSION :: 0x0f;
    OFFSET_EXTENDED_SF :: 0x10;
    DEF_CFA_SF :: 0x11;
    DEF_CFA_OFFSET_SF :: 0x12;
    VAL_OFFSET :: 0x13;
    VAL_OFFSET_SF :: 0x14;
    VAL_EXPRESSION :: 0x15;
    LO_USER :: 0x1b;
    HI_USER :: 0x3e;
}

// DWARF register numbers for x86-64 (System V ABI, figure 3.36).
Dwarf_Registers_x64 :: enum u8 {
    RAX :: 0;
    RDX :: 1;
    RCX :: 2;
    RBX :: 3;
    RSI :: 4;
    RDI :: 5;
    RBP :: 6;
    RSP :: 7;
    R8 :: 8;
    R9 :: 9;
    R10 :: 10;
    R11 :: 11;
    R12 :: 12;
    R13 :: 13;
    R14 :: 14;
    R15 :: 15;
    RA :: 16;
    XMM0 :: 17;
    XMM1 :: 18;
    XMM2 :: 19;
    XMM3 :: 20;
    XMM4 :: 21;
    XMM5 :: 22;
    XMM6 :: 23;
    XMM7 :: 24;
    XMM8 :: 25;
    XMM9 :: 26;
    XMM10 :: 27;
    XMM11 :: 28;
    XMM12 :: 29;
    XMM13 :: 30;
    XMM14 :: 31;
    XMM15 :: 32;
}
