// test: compile_fail
M :: #import "meow_hash";

main :: () {
    #asm { pxor value:, value; }
    M.MeowU64From(value, 2);
}

//= stderr
//| lane.jai:6:5: error[static-assert]: #assert failed: `INDEX >= 0 && INDEX < 2` is false
//|         M.MeowU64From(value, 2);
//|         ^^^^^^^^^^^^^^^^^^^^^^^
//| $STDLIB/meow_hash/registers.jai:14:5: note: in the expansion of `MeowU64From`
//|         #assert INDEX >= 0 && INDEX < 2;
//|         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
