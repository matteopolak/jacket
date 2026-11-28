// A note may hold spaces inside its parentheses: its text reaches the reader unchanged.
#import "Basic";

S :: struct {
    a: s64; @skip_on(.MACOS, reason = "two words") @range(1,64)
}

main :: () {
    info := cast(*Type_Info_Struct) type_info(S);
    notes := info.members[0].notes;

    assert(notes.count == 2, "both notes are kept");
    assert(notes[0] == "skip_on(.MACOS, reason = \"two words\")", "the spaces and the string are kept");
    assert(notes[1] == "range(1,64)", "the next note follows");
    print("ok\n");
}
