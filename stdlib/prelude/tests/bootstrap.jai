// test: only(.WINDOWS)
#assert size_of(Allocator) == 16;
#assert cast(u32) Type_Info_Tag.STRUCT == 7;
#assert cast(u32) Operating_System_Tag.MACOS == 6;
#assert size_of(Source_Code_Location) == 32;

//= exit 0
