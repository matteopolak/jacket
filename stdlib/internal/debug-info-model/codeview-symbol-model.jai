#scope_file
#import "Debug_Info";
#scope_export

// A decoded binary annotation: an opcode with up to two operands.
Cv_Annotation_Op :: struct {
    opcode: Codeview_Binary_Annotation_Opcode;
    operand1: Operand;
    operand2: Operand;

    Operand :: union {
        unsigned: u32;
        signed: s32;
    }
}
