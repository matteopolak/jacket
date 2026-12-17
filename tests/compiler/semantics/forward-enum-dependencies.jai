// Original reduction: explicitly valued enum members can depend on later members.
Flags :: enum_flags u32 {
    FIRST :: 1;
    MASK :: FIRST | LAST;
    LAST :: 4;
}

#assert Flags.MASK == xx 5;

program_result :: () -> s32 {
    return cast(s32) Flags.MASK;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
// Cites: [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 2:58:56], [@jblow-stream-2023-07-20-compiler-situation, 1:24:38]
