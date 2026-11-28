// Own minimal input supplied for the copied producer driver; no peer input was available.
R :: struct {
    touch :: (value: int) -> int {
        return value + 1;
    }
}

program_result :: () -> int {
    return R.touch(8);
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
