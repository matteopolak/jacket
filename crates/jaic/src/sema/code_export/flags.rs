//! Values of the flag fields of exported records, named as `stdlib/Compiler` declares them.

/// `Code_Node.node_flags`.
pub(super) mod node_flags {
    pub(crate) const ALLOWED_BY_CONTEXT: i64 = 0x4;
    pub(crate) const IS_PARENTHESIZED: i64 = 0x10;
}

/// `Code_Return.return_flags`.
pub(super) mod return_flags {
    pub(crate) const AUTO_INSERTED_FOR_QUICK_LAMBDA: i64 = 0x2;
}

/// `Code_Type_Instantiation.inst_flags`.
pub(super) mod inst_flags {
    pub(crate) const VARARGS: i64 = 0x1;
    pub(crate) const RESIZABLE: i64 = 0x2;
    pub(crate) const TYPE_OF_PROCEDURE: i64 = 0x4;
    pub(crate) const TYPE_DIRECTIVE: i64 = 0x8;
    pub(crate) const TYPE_DIRECTIVE_DISTINCT: i64 = 0x10;
    pub(crate) const TYPE_DIRECTIVE_ISA: i64 = 0x20;
    pub(crate) const ARRAY_VIEW: i64 = 0x40;
    pub(crate) const INTERFACE: i64 = 0x80;
}

/// `Code_Declaration.flags`.
pub(super) mod decl_flags {
    pub(crate) const IS_CONSTANT: i64 = 0x1;
    pub(crate) const IS_MARKED_AS_AS: i64 = 0x2;
    pub(crate) const IS_MARKED_AS_DISCARD: i64 = 0x4;
    pub(crate) const IS_ITERATOR: i64 = 0x8;
    pub(crate) const IS_IMPORTED: i64 = 0x10;
    pub(crate) const IS_UNINITIALIZED: i64 = 0x80;
    pub(crate) const AUTO_VALUE_BAKE: i64 = 0x4000;
    pub(crate) const SCOPE_FILE: i64 = 0x8_0000;
    pub(crate) const IS_GLOBAL: i64 = 0x10_0000;
    pub(crate) const HAS_SCOPE_MODIFIER: i64 = 0x20_0000;
}

/// `Code_Ident.flags`.
pub(super) mod ident_flags {
    pub(crate) const DEFINES_POLYMORPH_VARIABLE: i64 = 0x1;
    pub(crate) const IS_RHS_OF_DOT_DEREFERENCE: i64 = 0x2;
    pub(crate) const HAS_SCOPE_MODIFIER: i64 = 0x40;
    pub(crate) const DEFINES_BAKED_POLYMORPH_VARIABLE: i64 = 0x80;
    pub(crate) const HAS_INTERFACE_RESTRICTION: i64 = 0x100;
}

/// `Code_Literal.value_flags`.
pub(super) mod value_flags {
    pub(crate) const IS_A_NUMBER: i64 = 0x1;
    pub(crate) const HEX: i64 = 0x2;
    pub(crate) const FLOAT: i64 = 0x4;
    pub(crate) const BINARY: i64 = 0x20;
    pub(crate) const MINUS_SIGN: i64 = 0x40;
    pub(crate) const DEFAULTS_TO_FLOAT64: i64 = 0x100;
    pub(crate) const REQUIRES_FLOAT64: i64 = 0x200;
}

/// `Code_Cast.cast_flags`.
pub(super) mod cast_flags {
    pub(crate) const IS_AUTO: i64 = 0x4;
    pub(crate) const NO_BOUNDS_CHECK: i64 = 0x8;
    pub(crate) const TRUNCATE: i64 = 0x10;
    pub(crate) const FORCE: i64 = 0x80;
    pub(crate) const HAS_FUNCTION_SYNTAX: i64 = 0x800;
    pub(crate) const HAS_POSTFIX_SYNTAX: i64 = 0x1000;
}

/// `Code_If.if_flags`.
pub(super) mod if_flags {
    pub(crate) const IS_SWITCH_STATEMENT: i64 = 0x1;
    pub(crate) const IS_IFX: i64 = 0x2;
    pub(crate) const IS_STATIC: i64 = 0x4;
    pub(crate) const MARKED_AS_COMPLETE: i64 = 0x8;
}

/// `Code_If.static_if_flags`.
pub(super) mod static_if_flags {
    pub(crate) const EVALUATED_AS_TRUE: i64 = 0x1;
}

/// `Code_For.flags`.
pub(super) mod for_flags {
    pub(crate) const POINTER: i64 = 0x1;
    pub(crate) const REVERSE: i64 = 0x2;
}

/// `Code_Directive_Run.flags`.
pub(super) mod run_flags {
    pub(crate) const ASSERTION: i64 = 0x1;
}

/// `Code_Directive_Code.code_flags`.
pub(super) mod code_flags {
    pub(crate) const NULL: i64 = 0x2;
    pub(crate) const TYPED: i64 = 0x8;
}

/// `Code_Procedure_Header.procedure_flags`.
pub(super) mod procedure_flags {
    pub(crate) const ELSEWHERE: i64 = 0x1;
    pub(crate) const COMPILE_TIME_ONLY: i64 = 0x2;
    pub(crate) const POLYMORPHIC: i64 = 0x4;
    pub(crate) const DUMP: i64 = 0x10;
    pub(crate) const C_CALL: i64 = 0x20;
    pub(crate) const TYPE_ONLY: i64 = 0x40;
    pub(crate) const INTRINSIC: i64 = 0x80;
    pub(crate) const DEPRECATED: i64 = 0x100;
    pub(crate) const NO_CONTEXT: i64 = 0x200;
    pub(crate) const QUICK: i64 = 0x400;
    pub(crate) const CPP_METHOD: i64 = 0x1000;
    pub(crate) const NO_CALL: i64 = 0x2000;
    pub(crate) const EXPAND: i64 = 0x4000;
    pub(crate) const NO_DEBUG: i64 = 0x8000;
    pub(crate) const SYMMETRIC: i64 = 0x4_0000;
    pub(crate) const COMPILE_TIME: i64 = 0x20_0000;
    pub(crate) const COMPILER: i64 = 0x40_0000;
    pub(crate) const INLINE: i64 = 0x100_0000;
    pub(crate) const NO_INLINE: i64 = 0x200_0000;
}

/// `Code_Struct.textual_flags`, which also go into `Type_Info_Struct`.
pub(super) mod struct_flags {
    pub(crate) const IS_UNION: i64 = 0x2;
    pub(crate) const IS_TAGGED: i64 = 0x40;
    pub(crate) const IS_POLYMORPHIC: i64 = 0x100;
}

/// `Type_Info_Struct_Member.flags`.
pub(super) mod member_flags {
    pub(crate) const CONSTANT: i64 = 0x1;
    pub(crate) const USING: i64 = 0x4;
    pub(crate) const AS: i64 = 0x10;
}

/// `Type_Info_Variant.variant_flags`.
pub(super) mod variant_flags {
    pub(crate) const DISTINCT: i64 = 0x1;
    pub(crate) const ISA: i64 = 0x2;
}

/// `Code_Push_Context.push_context_flags`.
pub(super) mod push_context_flags {
    pub(crate) const IS_BACKTICKED: i64 = 0x1;
    pub(crate) const DEFER_POP: i64 = 0x2;
}

/// `Type_Info_Procedure.procedure_flags`.
pub(super) mod type_info_procedure_flags {
    pub(crate) const NO_CONTEXT: i64 = 0x8;
    pub(crate) const C_CALL: i64 = 0x20;
}
