Wide :: struct #align 16 {
    x: u8;
}

Either :: union #align 32 {
    x: u8;
    y: s64;
}

Sized :: struct(T: Type) #type_info_none #align size_of(T) {
    x: T;
}
