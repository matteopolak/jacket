// The fixed fields of a 32-bit DWARF line number program header (DWARF 5, section 6.2.4), in file order. `header_length` follows a 2-byte `version`, so it is 2-byte aligned and the struct is 16 bytes.
Line_Program_Header :: struct {
    size: u32;
    version: u16;
    header_length: u32 #align 2;
    minimum_instruction_length: u8;
    maximum_operations_per_instruction: u8;
    default_is_stmt: bool;
    line_base: s8;
    line_range: u8;
    opcode_base: u8;
}
