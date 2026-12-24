// Checks `condition`, reports a failure at the caller's line and returns whether it held. The
// other `expect*` checks work the same way; `jacket test` shows the line's source next to the
// message.
//
// ```jai
// expect(1 + 1 == 2);
// expect(1 + 1 == 2, "the arithmetic is off"); // the message replaces the default one
// expect(1 + 1 == 2, "% and % is not 2", 1, 1); // formatted, as by `print`
// ```
//
// - condition: what must be true.
// - message: what to report instead of the default.
// - args: values for the `%` markers in `message`. Without any, `message` is shown as it is. The compiler checks a
//   literal message as it checks `print`'s, so write a percent sign in one as `\%`.
// - loc: where the check is written, shown when it fails. Leave the default.
expect :: (condition: bool, message := "", args: ..Any, loc := #caller_location) -> bool {
    if condition return true;

    report_failure(loc, ifx args.count then tprint(message, ..args) else ifx message then as_written(message) else "expected true, got false");

    return false;
} @PrintLike

// `got` and `want` are compared by value: numbers of any width, strings, enums, arrays element
// by element (fixed, view and resizable alike) and structs member by member. Strings and arrays
// that differ get a diff.
//
// ```jai
// expect_equal(2 + 2, 4);
// expect_equal("abc", "abc");
// expect_equal(s32.[1, 2, 3], s32.[1, 2, 3]);
// expect_equal(2 + 2, 4, "cut point 3"); // on failure, the message leads the difference
//
// Color :: enum {
//     RED;
//     GREEN;
// }
// color := Color.GREEN;
// expect_equal(color, .GREEN);
// ```
//
// - got: the value under test.
// - want: the value it must equal.
// - message: what to say before the difference, such as which case of a loop failed.
// - loc: where the check is written, shown when it fails. Leave the default.
expect_equal :: (got: $T, want: $U, message := "", loc := #caller_location) -> bool
#modify {
    // Two values of one enum go to the overload below, where `want` may be written `.NAME`.
    return cast(*Type_Info) T != cast(*Type_Info) U || (cast(*Type_Info) T).type != .ENUM, "Use the enum overload.";
}

{
    return check_equal(got, want, message, loc);
}

// The same check for an enum `got`, so that `want` can be written without the type: `expect_equal(state, .WAITING)`.
expect_equal :: (got: $T, want: T, message := "", loc := #caller_location) -> bool
#modify {
    return (cast(*Type_Info) T).type == .ENUM, "Use the general overload.";
}

{
    return check_equal(got, want, message, loc);
}

// `|got - want| <= tolerance`. NaN is never near anything.
//
// ```jai,should_fail
// expect_near(0.5, 0.25, 0.1);
// ```
//
// ```jai,compile_fail
// expect_near("half", 0.5, 0.1);
// ```
//
// - got: the value under test.
// - want: the value it should be close to.
// - tolerance: the largest allowed difference.
// - loc: where the check is written, shown when it fails. Leave the default.
expect_near :: (got: float64, want: float64, tolerance: float64, loc := #caller_location) -> bool {
    difference := got - want;
    if difference < 0 difference = -difference;
    if difference <= tolerance return true;

    report_failure(loc, tprint("expected % within % of %, off by %", got, tolerance, want, difference));

    return false;
}

// Checks that `pointer` is null.
//
// ```jai
// p: *int;
// expect_null(p);
// ```
//
// - pointer: the pointer that must be null.
// - loc: where the check is written, shown when it fails. Leave the default.
expect_null :: (pointer: *$T, loc := #caller_location) -> bool {
    if pointer == null return true;
    report_failure(loc, tprint("expected null, got %", cast(*void) pointer));
    return false;
}

// Checks that `pointer` is not null.
//
// ```jai
// x := 1;
// expect_not_null(*x);
// ```
//
// - pointer: the pointer that must not be null.
// - loc: where the check is written, shown when it fails. Leave the default.
expect_not_null :: (pointer: *$T, loc := #caller_location) -> bool {
    if pointer != null return true;
    report_failure(loc, "expected a pointer, got null");
    return false;
}

// The `require` forms check the same way and, when the check fails, return from the procedure
// they are written in (which must return nothing). Use them when the rest of the test needs the
// check to hold. In a helper that returns a value, use the `expect` form instead.
//
// ```jai
// items: [..] int;
// array_add(*items, 1);
// require(items.count == 1);
// expect_equal(items[0], 1);
// ```
//
// - condition: what must be true.
// - message: what to report instead of the default.
// - args: values for the `%` markers in `message`, as for `expect`.
// - loc: where the check is written, shown when it fails. Leave the default.
require :: (condition: bool, message := "", args: ..Any, loc := #caller_location) #expand {
    if !expect(condition, message, ..args, loc = loc) `return;
} @PrintLike

// `expect_equal`, then returns from the calling procedure on a failure.
//
// ```jai
// require_equal(1 + 1, 2);
// ```
//
// - got: the value under test.
// - want: the value it must equal.
// - loc: where the check is written, shown when it fails. Leave the default.
require_equal :: (got: $T, want: $U, loc := #caller_location) #expand
#modify {
    return cast(*Type_Info) T != cast(*Type_Info) U || (cast(*Type_Info) T).type != .ENUM, "Use the enum overload.";
}

{
    if !expect_equal(got, want, loc = loc) `return;
}

// `require_equal` for an enum `got`, so that `want` can be written without the type.
require_equal :: (got: $T, want: T, loc := #caller_location) #expand
#modify {
    return (cast(*Type_Info) T).type == .ENUM, "Use the general overload.";
}

{
    if !expect_equal(got, want, loc = loc) `return;
}

// `expect_near`, then returns from the calling procedure on a failure.
//
// ```jai
// require_near(0.1 + 0.2, 0.3, 0.0001);
// ```
//
// - got: the value under test.
// - want: the value it should be close to.
// - tolerance: the largest allowed difference.
// - loc: where the check is written, shown when it fails. Leave the default.
require_near :: (got: float64, want: float64, tolerance: float64, loc := #caller_location) #expand {
    if !expect_near(got, want, tolerance, loc) `return;
}

// `expect_not_null`, then returns from the calling procedure on a failure.
//
// ```jai
// x := 1;
// require_not_null(*x);
// ```
//
// - pointer: the pointer that must not be null.
// - loc: where the check is written, shown when it fails. Leave the default.
require_not_null :: (pointer: *$T, loc := #caller_location) #expand {
    if !expect_not_null(pointer, loc) `return;
}

#scope_file

// `message` as it reads: the compiler's mark for `\%` in a literal becomes the percent sign it stands for.
as_written :: (message: string) -> string {
    text := copy_string(message,, temporary_allocator);

    for text if it == 31 text[it_index] = #char "%";

    return text;
}

check_equal :: (got: Any, want: Any, message: string, loc: Source_Code_Location) -> bool {
    if values_equal(got, want) return true;
    difference := describe_difference(got, want);
    report_failure(loc, ifx message then tprint("%: %", message, difference) else difference);
    return false;
}
