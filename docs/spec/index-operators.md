# Operator index

Every operator and the section that defines it.

## Arithmetic

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`+`](expressions/operators.md#arithmetic) | Integer division truncates its quotient. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |

## Comparison

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`==`](expressions/comparison.md#mixed-type-comparison) | Comparing values of different types is a type mismatch error, except between number types. | [Comparison and assignment: Mixed-type comparison](expressions/comparison.md#mixed-type-comparison) |
| [`!=`](expressions/comparison.md#strings) | Strings support the `==` and `!=` operators. | [Comparison and assignment: Strings](expressions/comparison.md#strings) |

## Logical

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`&&`](expressions/operator-overloading.md#evaluation) | Procedure-call rules govern an overloaded operator, because overloads are implemented as procedure calls. | [Operator overloading: Evaluation](expressions/operator-overloading.md#evaluation) |
| [`||`](compile-time/static-if.md#conditions) | A condition can compare `OS` with an operating-system enum member, such as `.WINDOWS`, and the code is included only when the comparison holds. | [Static if: Conditions](compile-time/static-if.md#conditions) |
| [`!`](expressions/operators.md#boolean-and-logical-operators) | Boolean operators short-circuit, so the right operand is evaluated only when the left operand does not determine the result. | [Operators and expressions: Boolean and logical operators](expressions/operators.md#boolean-and-logical-operators) |

## Bitwise

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`<<`](expressions/bit-operators.md#shift-operators) | The `<<` and `>>` operators have defined semantics and do not follow C's rules. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`>>`](expressions/bit-operators.md#shift-operators) | The `<<` and `>>` operators have defined semantics and do not follow C's rules. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`<<<`](expressions/bit-operators.md#rotate-operators) | The rotate operators are `<<<` and `>>>`, and both are bitwise integer rotate operators. | [Bitwise operators and shifts: Rotate operators](expressions/bit-operators.md#rotate-operators) |
| [`>>>`](expressions/bit-operators.md#rotate-operators) | The rotate operators are `<<<` and `>>>`, and both are bitwise integer rotate operators. | [Bitwise operators and shifts: Rotate operators](expressions/bit-operators.md#rotate-operators) |

## Assignment

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`=`](basics/declarations.md#declaration-forms) | Each declaration ties an identifier to a value. | [Variable declarations: Declaration forms](basics/declarations.md#declaration-forms) |
| [`+=`](expressions/comparison.md#assignment-operators) | Jai supports `:=` for assignment. | [Comparison and assignment: Assignment operators](expressions/comparison.md#assignment-operators) |
| [`-=`](statements/for-expansion.md#loop-controls) | Code in a `for_expansion` that contains no loop and does not map the loop controls can cause an infinite loop. | [for_expansion and iterator macros: Loop controls](statements/for-expansion.md#loop-controls) |
| [`||=`](expressions/operators.md#boolean-and-logical-operators) | Boolean operators short-circuit, so the right operand is evaluated only when the left operand does not determine the result. | [Operators and expressions: Boolean and logical operators](expressions/operators.md#boolean-and-logical-operators) |
| [`<<=`](expressions/comparison.md#statement-form) | An assignment is a statement. | [Comparison and assignment: Statement form](expressions/comparison.md#statement-form) |

## Pointers, members and subscripts

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`.*`](types/pointers.md#dereferencing) | The postfix `.*` operator dereferences a pointer (`*x` takes an address, and `<<p` is a deprecated older spelling of `p.*`). | [Pointers: Dereferencing](types/pointers.md#dereferencing) |
| [`.`](expressions/operators.md#member-access-and-subscripts) | Written as `x.y`, the dot is a binary operator whose precedence is 10. | [Operators and expressions: Member access and subscripts](expressions/operators.md#member-access-and-subscripts) |
| [`[]`](types/arrays.md#subscripting) | Square brackets subscript an array, and the result of a subscript has the element type of the array. | [Arrays and slices: Subscripting](types/arrays.md#subscripting) |
| [`[..]`](types/arrays.md#dynamically-sized-and-unsized-arrays) | Writing `[..]` before an element type produces a dynamically sized array, and writing `[]` produces an array type whose size is unknown. | [Arrays and slices: Dynamically sized and unsized arrays](types/arrays.md#dynamically-sized-and-unsized-arrays) |
| [`..`](statements/for-loops.md#range-form) | A range is written as `start..end` with integer bounds, and the loop iterates over the indices the range spans. | [for loops and for_expansion: Range form](statements/for-loops.md#range-form) |
| [`=>`](procedures/lambdas.md#quick-lambdas) | A quick lambda is written with the `=>` operator, with the parameters on its left and the body expression (or a block) on its right. | [Lambdas and nested procedures: Quick lambdas](procedures/lambdas.md#quick-lambdas) |

## Precedence

- [Casts and conversions: Precedence](types/casts.md#precedence): A prefix `cast(T)` or `xx` binds looser than the bitwise and shift operators and tighter than arithmetic. The bit operators `&`, `|`, `^`, `<<` and `>>` that follow its operand belong to the value being converted, and `+`, `-`, `*`, `/`, `%`, comparisons and the logical operators apply to the converted result. Postfix operators (`.`, `[]` and calls) bind before the cast. In `cast(u64) hi << 32` with a `u32` `hi`, the shift happens in `u32` and the high word is lost, so a conversion that must come first is parenthesized: `(cast(u64) hi) << 32`.
- [Operators and expressions: Precedence, associativity and grouping](expressions/operators.md#precedence-associativity-and-grouping): Almost all operators are left-associative, and no operator is right-associative. Casts bind less tightly than bit shifts and less tightly than `&`. The unary `-` operator has a precedence chosen to avoid unintuitive, error-prone grouping.
