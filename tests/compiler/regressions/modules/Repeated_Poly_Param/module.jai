// `$Key` is declared by the first parameter and repeated in the second one's type, whose default
// is a procedure.
#module_parameters ($Key: Type = u32, $to_key: (string) -> $Key = length_key);

length_key :: (s: string) -> u32 {
    return cast(u32) s.count;
}

key_of :: (s: string) -> Key {
    return to_key(s);
}
