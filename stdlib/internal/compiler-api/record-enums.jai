// Enums that fields of the compiler's records use.

// What has happened to a procedure body since the compiler produced it.
Body_History :: enum_flags u32 {
    // `compiler_modify_procedure` has replaced the statements of the body.
    ALREADY_MODIFIED :: 0x1;
}

// The kind of memory one block of the program's global data lives in.
Data_Segment_Kind :: enum u16 {
    BSS :: 0;
    DATA :: 1;
    RDATA :: 2;
    USER :: 5;
}
