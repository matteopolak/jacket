# Arrays and strings

The calculator's errors are hard to act on at the moment, since they say "not an expression" without saying where. To point at the token that went wrong, a token has to know where it is in the source. Also, `peek_token` tokenizes every token twice, once to look and once to take it. Tokenizing the source once into an array, with each token pointing at its own text inside the source, fixes both and allows error messages that underline the place. Variables arrive too: `width * height` with values supplied by the caller.

Jai has three kinds of array, and a string is a close relative of one of them.

## Fixed arrays

`[N] T` is an array of exactly `N` values of type `T`, stored one after another. `N` must be known when compiling. A literal is written `[ ... ]` (or `.[ ... ]`), or `string.[ ... ]` to give the element type when nothing else does, and `.count` is the length:

```jai
#import "Basic";

main :: () {
    inputs: [3] string = .["1 + 2", "width * height", "2 * (3 +"];
    print("% inputs, the last is \"%\"\n", inputs.count, inputs[inputs.count - 1]);

    lengths: [3] int;
    for inputs lengths[it_index] = it.count;
    print("lengths %\n", lengths);
}
```

Indices start at 0. Reading outside the array is caught: in a debug build every index is checked, and a bad one stops the program with a message that shows the index and the length. A parser that reads one token past the end, because nothing marked the end, stops here:

```jai should_fail
#import "Basic";

main :: () {
    tokens := string.["2", "*", "("]; // no END token after the last one
    index := 0;
    while tokens[index] != "" index += 1;
    print("%\n", index);
}
```

The tokenizer always adds an `END` token, so the parser can look at the next token without checking the count first.

## Array views

`[] T` is an array view: a pointer to the first element and a count. Any array of `T` turns into one, so a procedure that takes a view works for every length. The parser holds its tokens and the caller's variables as views and does not depend on where they are stored:

```jai program=calculator/arrays-and-strings.jai
Parser :: struct {
    tokens: [] Token;
    index: int;
    variables: [] Variable;
    error: string;
    error_at: Token;
}
```

Looking at the next token is now an array read, so each token is read once:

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

A view does not own its elements. `array_view(b, 1, 2)` looks at two elements of `b`, so changing `tail[0]` changes `b[1]`:

```jai
#import "Basic";

longest :: (inputs: [] string) -> string {
    best := inputs[0];
    for inputs if it.count > best.count best = it;
    return best;
}

main :: () {
    a := string.["1", "2 + 2"];
    b := string.["6 * 7", "(1 + 2) * 3", "8"];

    print("% | %\n", longest(a), longest(b));

    tail := array_view(b, 1, 2);
    print("% has longest %\n", tail, longest(tail));
}
```

## Resizable arrays

`[..] T` grows as you add to it, which suits tokens, since their number is not known until the source is read. `tokenize` reads the whole source into a `[..] Token` with `array_add`, each token with its `text` pointing into the source:

```jai program=calculator/arrays-and-strings.jai
// Splits the source into tokens. The last one is always END.
tokenize :: (source: string) -> [..] Token {
    tokens: [..] Token;
    pos := 0;

    while true {
        while pos < source.count && source[pos] == #char " " pos += 1;

        token: Token;
        start := pos;

        if pos == source.count {
            token.kind = .END;
        } else if is_digit(source[pos]) {
            token.kind = .NUMBER;
            value, _, rest := string_to_int(string.{ source.count - pos, source.data + pos });
            token.value = value;
            pos = source.count - rest.count;
        } else if is_alpha(source[pos]) {
            token.kind = .NAME;
            while pos < source.count && (is_alnum(source[pos]) || source[pos] == #char "_") pos += 1;
        } else {
            c := source[pos];

            pos += 1;

            if c == {
                case #char "+"; token = .{ kind = .OPERATOR, op = .ADD };
                case #char "-"; token = .{ kind = .OPERATOR, op = .SUBTRACT };
                case #char "*"; token = .{ kind = .OPERATOR, op = .MULTIPLY };
                case #char "/"; token = .{ kind = .OPERATOR, op = .DIVIDE };
                case #char "^"; token = .{ kind = .OPERATOR, op = .POWER };
                case #char "("; token.kind = .LEFT_PAREN;
                case #char ")"; token.kind = .RIGHT_PAREN;
                case; token.kind = .UNKNOWN;
            }
        }

        token.text = string.{ pos - start, source.data + start };
        array_add(*tokens, token);
        if token.kind == .END break;
    }

    return tokens;
}
```

`array_add` takes `*tokens`, the array's address, because it changes the array itself. `remove` inside a `for` drops the current element, and `array_find` searches. A resizable array allocates memory as it grows, and `array_free` gives it back; `defer` makes sure that happens when `calculate` returns:

```jai program=calculator/arrays-and-strings.jai
calculate :: (source: string, variables: [] Variable) -> result: int, error: string {
    tokens := tokenize(source);

    defer array_free(tokens);

    parser := Parser.{ tokens = tokens, variables = variables };
    tree := parse_expression(*parser);

    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

    return evaluate(tree), "";
}
```

[The context and allocators](memory.md) explains where that memory comes from.

A view also converts to a `[..] T`, by assigning it or passing it where a resizable array is expected. The resizable array borrows the view's elements: it has no capacity and no allocator of its own, so nothing is copied until it first grows. That growth copies the elements into new memory and leaves the view and its storage as they were. `array_free` and `array_reset` on an array that has not grown free nothing:

```jai
#import "Basic";

main :: () {
    fixed := int.[1, 2, 3];
    view: [] int = fixed;
    borrowed: [..] int = view;

    assert(borrowed.data == view.data && borrowed.allocated == 0);

    array_add(*borrowed, 4);
    assert(borrowed.data != view.data && borrowed.count == 4);
    assert(view.count == 3);

    array_free(borrowed);
}
```

Only the value converts. `array_add(*view, 4)` is an error, because a pointer to a view is not a pointer to a resizable array.

## Strings

A `string` is text as UTF-8 bytes: a count and a pointer, like an array view of `u8`. Indexing gives a byte, and `.count` is the number of bytes, not characters. `==` compares the bytes of two strings.

Because a string is only a count and a pointer, a token's text can point straight into the source with no copy. `string.{ count, data }` builds one from its two members, as `tokenize` does with `string.{ pos - start, source.data + start }`. Subtracting the source's pointer from a token's pointer gives the token's offset, which is the column an error message needs.

A name is looked up among the caller's variables with `==`. Now that names exist, `x` is a name like any other, so it no longer means multiplication:

```jai program=calculator/arrays-and-strings.jai

parse_primary :: (p: *Parser) -> *Node {
    token := peek(p);

    if token.kind == {
        case .NUMBER;
            next(p);
            return number(token.value);

        case .NAME;
            for p.variables {
                if it.name == token.text {
                    next(p);
                    return number(it.value);
                }
            }

            return fail(p, "unknown name");

        case .LEFT_PAREN;
            next(p);
            inner := parse_expression(p);
            if !inner return null;
            if peek(p).kind != .RIGHT_PAREN return fail(p, "expected `)`");

            next(p);

            return inner;

        case;
            return fail(p, "expected a number");
    }
}
```

The `String` module has the everyday operations, and each returns a string that points into the original where it can. Variables could come from text such as `width = 12`:

```jai
#import "Basic";
#import "String";

main :: () {
    for string.["width = 12", "  height=5 ", "depth"] {
        found, name, value := split_from_left(it, #char "=");
        if !found {
            print("% is not a definition\n", trim(it));
            continue;
        }

        number, ok := string_to_int(trim(value));
        print("[%] is % (%)\n", trim(name), number, ok);
    }

    print("%\n", split("1 + 2 + 3", " + "));
}
```

`string_to_int` from `Basic` returns the number, whether it worked and the text after the number, which the tokenizer uses to find where a number token ends.

## Building text

`String_Builder` collects text in pieces and turns it into one string at the end. `print_to_builder` formats into it the way `print` writes to the screen. The parser records the first token at fault with `fail`, and `format_error` shows the source with a `^` under it:

```jai program=calculator/arrays-and-strings.jai
// Shows the source with a `^` under the token the error is about.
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

`builder_to_string` copies the pieces into a new string that belongs to the caller, who frees it with `free`. For a short-lived string, `tprint` formats straight into temporary memory that needs no `free`.

Errors now show where they happened. The program still never gives memory back: every node comes from `New`, every error message from a `String_Builder`, and none of it is freed. One expression leaks a few hundred bytes, and a calculator that evaluates a line at a time for hours leaks without end. The next chapter fixes that without a single `free` in the parser.

More in the reference: [pointers and arrays](../spec/types/arrays.md), [strings and literals](../spec/types/strings.md), and the [String](../../stdlib/String) and [Basic](../../stdlib/Basic) modules.
