# Operator index

Every operator and the section that defines it.

## Arithmetic

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`+`](expressions/operators.md#arithmetic) | Integer division truncates the result, so eight divided by three is 2 with no fractional part. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`-`](expressions/operators.md#arithmetic) | Integer division truncates the result, so eight divided by three is 2 with no fractional part. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`*`](expressions/operators.md#arithmetic) | Integer division truncates the result, so eight divided by three is 2 with no fractional part. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`/`](expressions/operators.md#arithmetic) | Integer division truncates the result, so eight divided by three is 2 with no fractional part. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`%`](expressions/operators.md#arithmetic) | Integer division truncates the result, so eight divided by three is 2 with no fractional part. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |

## Comparison

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`==`](expressions/comparison.md#form) | `=` is valid only as a statement and cannot be nested inside an expression. | [Comparison and assignment: Form](expressions/comparison.md#form) |
| [`!=`](expressions/comparison.md#equality) | Comparing values of different types produces a type mismatch error, except that number types may be compared with each other. | [Comparison and assignment: Equality](expressions/comparison.md#equality) |
| [`<`](expressions/comparison.md#comparison-operators) | A comparison such as `>=` produces a `boolean` result. | [Comparison and assignment: Comparison operators](expressions/comparison.md#comparison-operators) |
| [`>`](expressions/comparison.md#comparison-operators) | A comparison such as `>=` produces a `boolean` result. | [Comparison and assignment: Comparison operators](expressions/comparison.md#comparison-operators) |
| [`<=`](expressions/comparison.md#comparison-operators) | A comparison such as `>=` produces a `boolean` result. | [Comparison and assignment: Comparison operators](expressions/comparison.md#comparison-operators) |
| [`>=`](expressions/comparison.md#comparison-operators) | A comparison such as `>=` produces a `boolean` result. | [Comparison and assignment: Comparison operators](expressions/comparison.md#comparison-operators) |

## Logical

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`&&`](expressions/operators.md#precedence-and-associativity) | Almost all operators are left-associative, and no operator is right-associative. | [Operators and expressions: Precedence and associativity](expressions/operators.md#precedence-and-associativity) |
| [`||`](expressions/operators.md#precedence-and-associativity) | Almost all operators are left-associative, and no operator is right-associative. | [Operators and expressions: Precedence and associativity](expressions/operators.md#precedence-and-associativity) |
| [`!`](expressions/operators.md#logical-operators) | Boolean operators use short-circuit evaluation. | [Operators and expressions: Logical operators](expressions/operators.md#logical-operators) |
| [`!!`](types/casts.md#casts-to-bool) | Applied to the literals 1 and 0, `xx` produces a `bool`. | [Casts and conversions: Casts to bool](types/casts.md#casts-to-bool) |

## Bitwise

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`&`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`|`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`^`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`~`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`<<`](expressions/bit-operators.md#shift-operators) | In infix position the left shift operator is spelled `<<`, and `>>` is the right shift. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`>>`](expressions/bit-operators.md#shift-operators) | In infix position the left shift operator is spelled `<<`, and `>>` is the right shift. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`<<<`](expressions/bit-operators.md#rotate-operators) | Jai has bitwise integer rotate operators, written `<<<` and `>>>`. | [Bitwise operators and shifts: Rotate operators](expressions/bit-operators.md#rotate-operators) |
| [`>>>`](expressions/bit-operators.md#rotate-operators) | Jai has bitwise integer rotate operators, written `<<<` and `>>>`. | [Bitwise operators and shifts: Rotate operators](expressions/bit-operators.md#rotate-operators) |

## Assignment

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`=`](basics/declarations.md#declaration-forms) | Each declaration ties an identifier to a value. | [Variable declarations: Declaration forms](basics/declarations.md#declaration-forms) |
| [`+=`](expressions/comparison.md#compound-assignment) | Compound assignment operators combine the current value of the variable on their left with the right operand and store the result back in that variable. | [Comparison and assignment: Compound assignment](expressions/comparison.md#compound-assignment) |
| [`-=`](statements/for-expansion.md#loop-controls) | Code in a `for_expansion` that contains no loop and does not map the loop controls can cause an infinite loop. | [for_expansion and iterator macros: Loop controls](statements/for-expansion.md#loop-controls) |
| [`*=`](expressions/comparison.md#compound-assignment) | Compound assignment operators combine the current value of the variable on their left with the right operand and store the result back in that variable. | [Comparison and assignment: Compound assignment](expressions/comparison.md#compound-assignment) |
| [`>>=`](expressions/bit-operators.md#shift-operators) | In infix position the left shift operator is spelled `<<`, and `>>` is the right shift. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`||=`](expressions/operators.md#logical-operators) | Boolean operators use short-circuit evaluation. | [Operators and expressions: Logical operators](expressions/operators.md#logical-operators) |

## Pointers, members and subscripts

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`.*`](statements/for-loops.md#iterating-by-pointer) | Writing `*` before the element name binds a pointer to each element, and the element is changed by dereferencing that pointer. | [for loops and for_expansion: Iterating by pointer](statements/for-loops.md#iterating-by-pointer) |
| [`.`](expressions/operators.md#member-access-and-subscripts) | The `.` operator is binary and has precedence 10, and it accesses struct members. | [Operators and expressions: Member access and subscripts](expressions/operators.md#member-access-and-subscripts) |
| [`[]`](types/arrays.md#subscripting) | Square brackets subscript an array, and the result of a subscript has the element type of the array. | [Arrays and slices: Subscripting](types/arrays.md#subscripting) |
| [`[..]`](types/arrays.md#dynamically-sized-and-unsized-arrays) | Writing `[..]` before an element type produces a dynamically sized array, and writing `[]` produces an array type whose size is unknown. | [Arrays and slices: Dynamically sized and unsized arrays](types/arrays.md#dynamically-sized-and-unsized-arrays) |
| [`..`](statements/for-loops.md#range-form) | A range is written as `start..end` with integer bounds, and the loop iterates over the indices the range spans. | [for loops and for_expansion: Range form](statements/for-loops.md#range-form) |
| [`=>`](procedures/lambdas.md#quick-lambdas) | A quick lambda is written with the `=>` operator, with the parameters on its left and the body expression (or a block) on its right. | [Lambdas and nested procedures: Quick lambdas](procedures/lambdas.md#quick-lambdas) |

## Precedence

- [Operators and expressions: Precedence and associativity](expressions/operators.md#precedence-and-associativity): Almost all operators are left-associative, and no operator is right-associative. Parentheses override the default grouping, since the enclosed expression is evaluated first. Code does not need parentheses around every subexpression.
- [Operator precedence: Operator precedence](expressions/precedence.md#operator-precedence): Which binary operator takes its operands before which, for each pair that public code shows.
- [Bitwise operators and shifts: Operator precedence](expressions/bit-operators.md#operator-precedence): Unary bitwise operators share their precedence with unary minus. The `~` operator is one of them.
