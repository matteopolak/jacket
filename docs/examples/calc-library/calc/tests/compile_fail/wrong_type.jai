#import "calc";

main :: () {
    calculate(42, .[], .[]);
}

//= stderr
//| wrong_type.jai:4:15: error[call-mismatch]: in call to `calculate`: argument of type `s64` does not match parameter type `string`
//|         calculate(42, .[], .[]);
//|                   ^^
//| <calc-library>/calc/module.jai:43:14: note: `calculate` is declared here
//|     calculate :: (source: string, variables: [] Variable, history: [] float64) -> value: float64, error: string {
//|                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| help: to turn a number into text, format it: `tprint("%", value)` (from Basic)
//|
