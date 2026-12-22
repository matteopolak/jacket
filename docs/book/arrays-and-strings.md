# Arrays and strings

By the end of this chapter the calculator will get through a page of input like this one, where lines can use named values and refer back to earlier answers, and where a mistake is pointed out under the place it happened:

```jai program=calculator/arrays-and-strings.jai
INPUT :: #string END
2 + 3 * 4
10 / 4
$1 - $2
width * 2.5
2 * (3 +
depth + 1
END
```

`#string END` starts a string that runs over several lines, up to a line holding only the word you chose. The rest of what we need comes down to arrays, of which strings turn out to be a close relative.

## Fixed arrays

`[4] float64` is four numbers in a row, with the length part of the type. They live wherever the variable does, on the stack or inside a struct, and assigning the array copies all of them. `.[ ... ]` is an array literal:

```jai
#import "Basic";

main :: () {
    sides: [3] float64 = .[3, 4, 5];
    doubled := sides;
    for * doubled it.* *= 2;

    print("% % %\n", sides, doubled, doubled.count);
}
```

Every index is checked in a debug build. A constant index that's out of range doesn't get as far as running, but one that's computed stops the program where it happens:

```jai should_fail
#import "Basic";

main :: () {
    sides: [3] float64 = .[3, 4, 5];
    for i: 0..sides.count print("%\n", sides[i]);
}
```

The range includes its end, so the last pass asks for `sides[3]`. Looping over the array itself, `for sides`, avoids the question.

## Views

A procedure that adds up numbers shouldn't care how many there are. The type for that is `[] float64`, a view, which is just a count and a pointer to numbers that are stored somewhere else. Arrays of any kind convert to a view on their own:

```jai
#import "Basic";

total :: (values: [] float64) -> float64 {
    sum: float64;
    for values sum += it;
    return sum;
}

main :: () {
    fixed: [3] float64 = .[1, 2, 3];
    growing: [..] float64;
    defer array_free(growing);
    array_add(*growing, 4, 5);

    print("% % %\n", total(fixed), total(growing), total(.[10, 20]));
}
```

Passing a view copies the two fields and none of the elements, so it's cheap, and writing through it changes the original. It also means that a view is only as good as the storage behind it. One that you keep around won't notice elements added later, and if the array has had to move to make room, it's left pointing at memory that has been freed. For a view of just part of an array, `array_view(sides, 1, 2)` gives the two elements starting at index 1, again without copying them.

The calculator's parser takes its tokens this way, along with the named values, and walks them with an index:

```jai program=calculator/arrays-and-strings.jai
Parser :: struct {
    tokens: [] Token;
    index: int;
    variables: [] Variable;
    history: [] float64;
    error: string;
    error_at: Token;
}
```

```jai program=calculator/arrays-and-strings.jai
peek :: (p: *Parser) -> Token {
    return p.tokens[p.index];
}

next :: (p: *Parser) -> Token {
    token := p.tokens[p.index];
    if token.kind != .END p.index += 1;
    return token;
}
```

Having all the tokens at once makes looking ahead trivial, so `peek_token`, with its saving and restoring, is gone.

## Resizable arrays

How many tokens a line has isn't known until it has been read, so `tokenize` collects them in a `[..] Token`. It starts empty without allocating anything, `array_add` appends and grows the storage as needed, and `array_free` gives it back:

```jai program=calculator/arrays-and-strings.jai
    tokens := tokenize(source);

    defer array_free(tokens);
```

`array_add` can change the count and move the elements, so it takes a pointer to the array, and so must any procedure of yours that appends to one. Returning the array, as `tokenize` does, hands over responsibility for freeing it along with the elements.

A view can also be turned into a resizable array, which is useful to know before you run into it. The result borrows the view's storage, and its `allocated` field is 0 to say that it owns nothing. The first `array_add` copies everything into memory of its own and leaves the original alone:

```jai
#import "Basic";

main :: () {
    digits := int.[1, 2, 3];
    view: [] int = digits;
    longer: [..] int = view;

    print("shared: %, allocated: %\n", longer.data == digits.data, longer.allocated);
    array_add(*longer, 4);
    print("shared: %, % and %\n", longer.data == digits.data, longer, digits);

    array_free(longer);
}
```

## Strings

A `string` is a count and a pointer to bytes, so it behaves much like a `[] u8`: you can index it, loop over it and ask for its `.count`, and copying it copies no text. No zero byte marks the end. Two strings are compared with `==`, which looks at the contents.

Since a string is only a pointer and a length, you can make one that refers to part of another without copying, by filling in those two fields. Each token keeps its text that way, as a window onto the input line:

```jai program=calculator/arrays-and-strings.jai
        token.text = string.{ pos - start, source.data + start };
        array_add(*tokens, token);
        if token.kind == .END break;
```

The same lifetime rule applies as for any view: these are good for as long as the line is.

For numbers, `Basic` has `string_to_float64` and `string_to_int`, which read as much as they can from the front of a string and return the value, whether they found one, and the remainder. That remainder tells the tokenizer where to carry on, and using these gives the calculator decimals for free:

```jai program=calculator/arrays-and-strings.jai
        } else if is_digit(source[pos]) {
            token.kind = .NUMBER;
            value, _, rest := string_to_float64(advance(source, pos));
            token.value = value;
            pos = source.count - rest.count;
        } else if is_alpha(source[pos]) {
```

For splitting and trimming there is the `String` module. The pieces it returns are views into the text you gave it:

```jai
#import "Basic";
#import "String";

main :: () {
    found, name, value := split_from_left("  width = 12 ", #char "=");
    print("% [%] [%]\n", found, trim(name), trim(value));
    print("%\n", split("1,2,,3", ","));
}
```

`main` in the calculator uses `split` to turn its input into lines.

## Building text

To point at a mistake, the calculator prints the line with a `^` underneath the offending token. The token's text is a window onto the line, so subtracting the two pointers gives its column. The message itself is assembled piece by piece in a `String_Builder`:

```jai program=calculator/arrays-and-strings.jai
// The input with a `^` under the token the error is about.
format_error :: (source: string, at: Token, message: string) -> string {
    builder: String_Builder;
    column := at.text.data - source.data;

    print_to_builder(*builder, "  %\n  ", source);
    for 1..column append(*builder, " ");
    for 1..max(at.text.count, 1) append(*builder, "^");

    print_to_builder(*builder, " %", message);

    return builder_to_string(*builder);
}
```

`print_to_builder` formats the way `print` does, and `builder_to_string` returns everything as one newly allocated string. When all you need is a single formatted string, `sprint` does it in one call.

## Referring to earlier results

A name is now looked up among the variables, and `$2` picks an entry out of the history, which arrives in the parser as a view:

```jai program=calculator/arrays-and-strings.jai
        case .HISTORY;
            index := cast(int) token.value;
            if index < 1 || index > p.history.count return fail(p, "no result with that number");

            next(p);

            return number(p.history[index - 1]);
```

The history itself is a resizable array owned by `main`, which appends each answer after printing it, and at the end lists them with the newest first, using `for <` so that `it_index` still gives each result its own number:

```jai program=calculator/arrays-and-strings.jai
    print("history, newest first:\n");
    for < history print("  $% = %\n", it_index + 1, it);
```

The reference pages on [arrays](../spec/types/arrays.md) and [strings](../spec/types/strings.md) list the other operations.
