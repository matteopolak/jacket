// test: compile_fail
V :: #import "internal/codecs/base64-symbol-values";

main :: () {
    V.STANDARD_SYMBOL_VALUES[0] = 0;
}
