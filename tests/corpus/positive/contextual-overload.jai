Number :: struct { value: u8; extra: int = 6; }
Flag :: struct { value: bool; }
choose :: (item: Number) -> int { return cast(int) item.value + item.extra; }
choose :: (item: Flag) -> int { return 42; }
program_result :: () -> int { return choose(.{value=7}); }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
