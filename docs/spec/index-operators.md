# Operator index

Every operator and the section that defines it.

## Arithmetic

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`+`](expressions/operators.md#arithmetic) | The `+` operator is defined for numbers and not for strings, and there is no string concatenation operator. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`-`](expressions/operators.md#arithmetic) | The `-` operator checks the signedness of its operands strictly. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`*`](expressions/operators.md#arithmetic) | `*` applied to two numbers gives their product, and a prefix `-` gives the negative of its operand. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`/`](expressions/operators.md#arithmetic) | The `/` operator on two integers truncates the result, so eight divided by three is 2 with no fractional part. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |
| [`%`](expressions/operators.md#arithmetic) | The `%` operator yields the remainder of integer division, so `8 % 3` is 2. | [Operators and expressions: Arithmetic](expressions/operators.md#arithmetic) |

## Comparison

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`==`](expressions/comparison.md#results-and-equality) | The `==` operator yields true if its two operands are equal, and `!=` yields true if they differ. | [Comparison and assignment: Results and equality](expressions/comparison.md#results-and-equality) |
| [`!=`](expressions/comparison.md#results-and-equality) | The `==` operator yields true if its two operands are equal, and `!=` yields true if they differ. | [Comparison and assignment: Results and equality](expressions/comparison.md#results-and-equality) |
| [`<`](expressions/comparison.md#ordering) | The `<` operator gives true when its left operand is below its right operand, and `>` gives true when the left operand is above the right, so equal operands satisfy neither. | [Comparison and assignment: Ordering](expressions/comparison.md#ordering) |
| [`>`](expressions/comparison.md#ordering) | The `<` operator gives true when its left operand is below its right operand, and `>` gives true when the left operand is above the right, so equal operands satisfy neither. | [Comparison and assignment: Ordering](expressions/comparison.md#ordering) |
| [`<=`](expressions/comparison.md#ordering) | The `<=` operator gives true when the left operand is below the right one or equal to it, and `>=` holds when the left operand is not less than the right one. | [Comparison and assignment: Ordering](expressions/comparison.md#ordering) |
| [`>=`](expressions/comparison.md#ordering) | The `<=` operator gives true when the left operand is below the right one or equal to it, and `>=` holds when the left operand is not less than the right one. | [Comparison and assignment: Ordering](expressions/comparison.md#ordering) |

## Logical

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`&&`](expressions/operators.md#logical-operators) | Boolean operators, `&&` and `\|\|` among them, use short-circuit evaluation. | [Operators and expressions: Logical operators](expressions/operators.md#logical-operators) |
| [`\|\|`](expressions/operators.md#logical-operators) | Boolean operators, `&&` and `\|\|` among them, use short-circuit evaluation. | [Operators and expressions: Logical operators](expressions/operators.md#logical-operators) |
| [`!`](expressions/operators.md#logical-operators) | `!` converts its operand to `bool` and negates it. | [Operators and expressions: Logical operators](expressions/operators.md#logical-operators) |
| [`!!`](types/casts.md#boolean-conversions) | Applying `!!` to an integer yields a `bool`, true when it is nonzero. | [Casts and conversions: Boolean conversions](types/casts.md#boolean-conversions) |

## Bitwise

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`&`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`\|`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`^`](expressions/bit-operators.md#bitwise-operators) | The operators `&`, `\|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`~`](expressions/bit-operators.md#bitwise-operators) | The unary `~` operator inverts every bit of its operand. | [Bitwise operators and shifts: Bitwise operators](expressions/bit-operators.md#bitwise-operators) |
| [`<<`](expressions/bit-operators.md#shift-operators) | In infix position, `<<` is the left shift and `>>` is the right shift. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`>>`](expressions/bit-operators.md#shift-operators) | In infix position, `<<` is the left shift and `>>` is the right shift. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`<<<`](expressions/bit-operators.md#rotate-operators) | Jai has bitwise integer rotate operators, written `<<<` and `>>>`. | [Bitwise operators and shifts: Rotate operators](expressions/bit-operators.md#rotate-operators) |
| [`>>>`](expressions/bit-operators.md#rotate-operators) | Jai has bitwise integer rotate operators, written `<<<` and `>>>`. | [Bitwise operators and shifts: Rotate operators](expressions/bit-operators.md#rotate-operators) |

## Assignment

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`=`](basics/declarations.md#declaration-forms) | A variable declaration lists the name, then a colon, the type, `=` and the initial value, and without the type the compiler takes it from the value. | [Variable declarations: Declaration forms](basics/declarations.md#declaration-forms) |
| [`+=`](expressions/comparison.md#compound-assignment-operators) | `+=` adds its right operand to the left operand and stores the sum there. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`-=`](expressions/comparison.md#compound-assignment-operators) | `-=` subtracts the right operand from the variable, so `x -= 1` turns 5 into 4. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`*=`](expressions/comparison.md#compound-assignment-operators) | `*=` multiplies the variable by the right operand and stores the product; on a vector, it multiplies every component. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`/=`](expressions/comparison.md#compound-assignment-operators) | `/=` divides the variable by the right operand and stores the quotient, so `pixelation /= 2` turns 8 into 4. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`%=`](expressions/comparison.md#compound-assignment-operators) | `%=` stores the remainder of `w` divided by `size`, so `w %= size` leaves 2 when `w` is 7 and `size` is 5. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`&=`](expressions/comparison.md#compound-assignment-operators) | `&=` keeps only the bits set in both values, so `cpu.psr &= 0x00ffffff` turns 0x12345678 into 0x345678. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`\|=`](expressions/comparison.md#compound-assignment-operators) | `\|=` turns on every bit present in either value, so `win.flags \|= flags` combines 0b0101 and 0b0010 into 0b0111, which is 7. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`^=`](expressions/comparison.md#compound-assignment-operators) | `^=` stores the bitwise exclusive-or of the variable and the right operand, so `a ^= b` turns 6 into 5 when `b` is 3. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`<<=`](expressions/comparison.md#compound-assignment-operators) | `<<=` shifts the variable left by the amount on its right, so `cpu.ee_read <<= 1` turns 3 into 6. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |
| [`>>=`](expressions/bit-operators.md#shift-operators) | The `>>=` form applies a right shift to a variable and writes the outcome back into it. | [Bitwise operators and shifts: Shift operators](expressions/bit-operators.md#shift-operators) |
| [`\|\|=`](expressions/comparison.md#compound-assignment-operators) | `\|\|=` stores true in the variable when either operand holds true, and stores false only when neither does. | [Comparison and assignment: Compound assignment operators](expressions/comparison.md#compound-assignment-operators) |

## Pointers, members and subscripts

| Operator | Summary | Defined in |
| --- | --- | --- |
| [`.*`](types/pointers.md#dereference) | A pointer is dereferenced with a postfix `.*`, and a prefix `*` takes the address of a value. | [Pointers: Dereference](types/pointers.md#dereference) |
| [`.`](expressions/operators.md#member-access-and-subscripts) | The `.` operator accesses struct members. | [Operators and expressions: Member access and subscripts](expressions/operators.md#member-access-and-subscripts) |
| [`[]`](types/arrays.md#subscripting) | The subscript operator `[]` reads or writes an element, with the array on the left and the index inside the brackets, and the result has the element type of the array. | [Arrays and slices: Subscripting](types/arrays.md#subscripting) |
| [`[..]`](types/arrays.md#dynamically-sized-and-unsized-arrays) | Writing `[..]` before an element type produces a resizable array, and writing `[]` produces a view, whose length is not part of its type. | [Arrays and slices: Dynamically sized and unsized arrays](types/arrays.md#dynamically-sized-and-unsized-arrays) |
| [`..`](statements/for-loops.md#range-form) | A range is written as `start..end` with integer bounds, and the loop visits every integer from `start` to `end`, both included. | [for loops: Range form](statements/for-loops.md#range-form) |
| [`=>`](procedures/lambdas.md#quick-lambdas) | A quick lambda is written with `=>`, with the parameters on its left and the body expression, or a block, on its right. | [Lambdas and nested procedures: Quick lambdas](procedures/lambdas.md#quick-lambdas) |

## Precedence

- [Operators and expressions: Precedence and associativity](expressions/operators.md#precedence-and-associativity): Binary operators are left-associative, and none is right-associative. Parentheses override the default grouping, since the enclosed expression is evaluated first.
- [Operator precedence: Operator precedence](expressions/precedence.md#operator-precedence): Which binary operator takes its operands before which, for each pair that public code shows.
