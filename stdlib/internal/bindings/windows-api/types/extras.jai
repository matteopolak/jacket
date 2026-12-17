// Written by hand beside the generated declarations: what an operator on the records of this part has to be declared with.

// guiddef.h: two GUIDs are equal when all 16 bytes are, as its C++ `operator==` compares them. A pointer to a GUID, such
// as an event's provider id, compares with a GUID value too.
// Sources: [@creikey/fastcord, src/platform/platform_windows.jai:1222]
operator == :: inline (a: GUID, b: GUID) -> bool {
    if a.Data1 != b.Data1 || a.Data2 != b.Data2 || a.Data3 != b.Data3 return false;
    for a.Data4 if it != b.Data4[it_index] return false;
    return true;
}

// Compares the GUID `a` points to with `b`.
// Sources: [@creikey/fastcord, src/platform/platform_windows.jai:1222]
operator == :: inline (a: *GUID, b: GUID) -> bool #symmetric {
    return a.* == b;
}
