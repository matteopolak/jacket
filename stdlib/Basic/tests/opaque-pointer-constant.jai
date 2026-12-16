// A pointer constant cast from an integer keeps its address bits at compile time and at run time.
handle :: cast(*void) 0x80000001;
#assert cast(u64) handle == 0x80000001;

main :: () {
    assert(cast(u64) handle == 0x80000001);
}

#import "Basic";

//= stdout
