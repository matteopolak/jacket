// Enums that fields of the compiler's records use.

// The kind of memory one block of the program's global data lives in.
Data_Segment_Kind :: enum u16 {
    BSS :: 0;
    DATA :: 1;
    RDATA :: 2;
    USER :: 5;
}
