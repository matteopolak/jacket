compare_and_swap :: (pointer: *$T, old: T, new: T) -> (success: bool, old_value: T) #intrinsic;
program_result :: () -> int {
    value: int = 3;
    success, previous := compare_and_swap(*value, 3, 7);
    if success && previous == 3 return value;
    return 0;
}
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
