//! The DWARF 4 constants the encoder uses (DWARF Debugging Information Format, version 4,
//! chapters 7 and 6.2).
#![allow(missing_docs, reason = "the names are the specification's")]

pub(crate) type Tag = u16;
pub(crate) type At = u16;

pub(crate) const DW_TAG_ARRAY_TYPE: Tag = 0x01;
pub(crate) const DW_TAG_ENUMERATION_TYPE: Tag = 0x04;
pub(crate) const DW_TAG_FORMAL_PARAMETER: Tag = 0x05;
pub(crate) const DW_TAG_LEXICAL_BLOCK: Tag = 0x0b;
pub(crate) const DW_TAG_MEMBER: Tag = 0x0d;
pub(crate) const DW_TAG_POINTER_TYPE: Tag = 0x0f;
pub(crate) const DW_TAG_COMPILE_UNIT: Tag = 0x11;
pub(crate) const DW_TAG_STRUCTURE_TYPE: Tag = 0x13;
pub(crate) const DW_TAG_TYPEDEF: Tag = 0x16;
pub(crate) const DW_TAG_UNION_TYPE: Tag = 0x17;
pub(crate) const DW_TAG_SUBRANGE_TYPE: Tag = 0x21;
pub(crate) const DW_TAG_BASE_TYPE: Tag = 0x24;
pub(crate) const DW_TAG_ENUMERATOR: Tag = 0x28;
pub(crate) const DW_TAG_SUBPROGRAM: Tag = 0x2e;
pub(crate) const DW_TAG_VARIABLE: Tag = 0x34;

pub(crate) const DW_AT_LOCATION: At = 0x02;
pub(crate) const DW_AT_NAME: At = 0x03;
pub(crate) const DW_AT_BYTE_SIZE: At = 0x0b;
pub(crate) const DW_AT_STMT_LIST: At = 0x10;
pub(crate) const DW_AT_LOW_PC: At = 0x11;
pub(crate) const DW_AT_HIGH_PC: At = 0x12;
pub(crate) const DW_AT_LANGUAGE: At = 0x13;
pub(crate) const DW_AT_COMP_DIR: At = 0x1b;
pub(crate) const DW_AT_CONST_VALUE: At = 0x1c;
pub(crate) const DW_AT_PRODUCER: At = 0x25;
pub(crate) const DW_AT_PROTOTYPED: At = 0x27;
pub(crate) const DW_AT_COUNT: At = 0x37;
pub(crate) const DW_AT_DATA_MEMBER_LOCATION: At = 0x38;
pub(crate) const DW_AT_DECL_FILE: At = 0x3a;
pub(crate) const DW_AT_DECL_LINE: At = 0x3b;
pub(crate) const DW_AT_ENCODING: At = 0x3e;
pub(crate) const DW_AT_EXTERNAL: At = 0x3f;
pub(crate) const DW_AT_FRAME_BASE: At = 0x40;
pub(crate) const DW_AT_TYPE: At = 0x49;
pub(crate) const DW_AT_RANGES: At = 0x55;

pub(crate) const DW_FORM_ADDR: u8 = 0x01;
pub(crate) const DW_FORM_STRING: u8 = 0x08;
pub(crate) const DW_FORM_SDATA: u8 = 0x0d;
pub(crate) const DW_FORM_UDATA: u8 = 0x0f;
pub(crate) const DW_FORM_REF4: u8 = 0x13;
pub(crate) const DW_FORM_SEC_OFFSET: u8 = 0x17;
pub(crate) const DW_FORM_EXPRLOC: u8 = 0x18;
pub(crate) const DW_FORM_FLAG_PRESENT: u8 = 0x19;

pub(crate) const DW_ATE_BOOLEAN: u64 = 0x02;
pub(crate) const DW_ATE_FLOAT: u64 = 0x04;
pub(crate) const DW_ATE_SIGNED: u64 = 0x05;
pub(crate) const DW_ATE_UNSIGNED: u64 = 0x07;
pub(crate) const DW_ATE_UNSIGNED_CHAR: u64 = 0x08;

/// `DW_LANG_C99`.
pub(crate) const DW_LANG_C99: u64 = 0x0c;

pub(crate) const DW_OP_ADDR: u8 = 0x03;
pub(crate) const DW_OP_DEREF: u8 = 0x06;
pub(crate) const DW_OP_REG0: u8 = 0x50;
pub(crate) const DW_OP_REGX: u8 = 0x90;
pub(crate) const DW_OP_FBREG: u8 = 0x91;
pub(crate) const DW_OP_STACK_VALUE: u8 = 0x9f;
/// WebAssembly's location operator (the `DW_OP_WASM_location` extension).
pub(crate) const DW_OP_WASM_LOCATION: u8 = 0xed;

pub(crate) const DW_LNS_COPY: u8 = 1;
pub(crate) const DW_LNS_ADVANCE_PC: u8 = 2;
pub(crate) const DW_LNS_ADVANCE_LINE: u8 = 3;
pub(crate) const DW_LNS_SET_FILE: u8 = 4;
pub(crate) const DW_LNS_SET_COLUMN: u8 = 5;
pub(crate) const DW_LNS_CONST_ADD_PC: u8 = 8;
pub(crate) const DW_LNS_SET_PROLOGUE_END: u8 = 10;
pub(crate) const DW_LNE_END_SEQUENCE: u8 = 1;
pub(crate) const DW_LNE_SET_ADDRESS: u8 = 2;
