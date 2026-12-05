// Type_Info_Enum has no notes field: enum notes only reach metaprograms through Code_Enum.
Mode :: enum { A; B; }

main :: () {
    n := type_info(Mode).notes;
}
