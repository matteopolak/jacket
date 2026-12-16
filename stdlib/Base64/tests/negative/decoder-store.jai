// test: compile_fail
V :: #import "internal/codecs/base64-symbol-values";

main :: () {
    V.STANDARD_SYMBOL_VALUES[0] = 0;
}

//= stderr
//| decoder-store.jai:5:5: error[cannot-assign-constant]: cannot assign into the constant `V.STANDARD_SYMBOL_VALUES`
//|         V.STANDARD_SYMBOL_VALUES[0] = 0;
//|         ^^^^^^^^^^^^^^^^^^^^^^^^^^^
//|
