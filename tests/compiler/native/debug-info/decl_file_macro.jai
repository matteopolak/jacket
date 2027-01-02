// Ours: the macro of decl_file.jai, whose local is declared in this file.
add_one :: (value: int) #expand {
    from_macro := value + 1;
    print("%\n", from_macro);
}
