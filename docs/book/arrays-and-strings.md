# Arrays and strings

When the calculator rejects an expression, all it says is "not an expression", which leaves you to find the mistake yourself. To point at the token that went wrong, the calculator has to know where in the source each token came from. There is waste to clean up too: `peek_token` tokenizes a token to look at it, and then the same token is tokenized again to take it.

Both problems go away if the source is tokenized once, into an array, with each token pointing at its own text inside the source. Error messages can then underline the spot. The calculator also gets variables, so that `width * height` works with values the caller supplies.

Jai has three kinds of array, and strings turn out to be closely related to one of them.

## Fixed arrays

`[N] T` is exactly `N` values of type `T`, stored one after another, where `N` is known at compile time. `.count` is the length. A literal is written `[ ... ]` or `.[ ... ]`. When nothing around it says what type the elements are, put the type in front, as in `string.[ ... ]`:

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

Indices start at 0, and a debug build checks every one of them. An index outside the array stops the program with a message that shows the index and the length. This catches a mistake that is easy to make in a parser, running past the last token because nothing marks the end:

```jai should_fail
#import "Basic";

main :: () {
    tokens := string.["2", "*", "("]; // no END token after the last one
    index := 0;
    while tokens[index] != "" index += 1;
    print("%\n", index);
}
```

The calculator's tokenizer always puts an `END` token last, so the parser can look at the next token without checking the count first.

## Array views

`[] T` is an array view, which is a pointer to a first element and a count. Any array of `T` converts to one, so a procedure that takes a view works on arrays of every length. The parser holds its tokens and the caller's variables as views, and doesn't care where they are stored:

```jai program=calculator/arrays-and-strings.jai
Parser :: struct {
    tokens: [] Token;
    index: int;
    variables: [] Variable;
    error: string;
    error_at: Token;
}
```

Looking at the next token is now just an array read, and no token has to be tokenized twice:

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

A view doesn't own its elements. `array_view(b, 1, 2)` is a window onto two elements of `b`, so changing `tail[0]` changes `b[1]`:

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

Nobody knows how many tokens there are until the source has been read, so the tokenizer needs an array that can grow. That is `[..] T`. `tokenize` goes through the source, adds each token with `array_add`, and points the token's `text` at the characters it came from:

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

`array_add` changes the array, so it takes the array's address, `*tokens`. Two other operations come up often: `array_find` searches an array, and `remove`, inside a `for`, drops the current element.

Growing means allocating memory, which `array_free` gives back. A `defer` makes sure that happens when `calculate` returns:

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

A view also converts to a `[..] T`. Assign it to one, or pass it where one is expected, and the resizable array borrows the view's elements. It has no capacity or allocator of its own, and nothing is copied until the first time it grows. Then the elements move into new memory, and the view and its storage stay as they were. Until it has grown, `array_free` and `array_reset` free nothing:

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

Only the view itself converts, not a pointer to it, so `array_add(*view, 4)` is an error.

## Strings

A `string` is UTF-8 text stored as a count and a pointer, much like a view of `u8`. Indexing gives you a byte, and `.count` is the number of bytes, not characters. `==` compares the bytes of two strings.

This is why a token's text can point straight into the source without a copy. `string.{ count, data }` builds a string from its two members, as `tokenize` does with `string.{ pos - start, source.data + start }`. It also gives an error message its column: subtract the source's pointer from the token's pointer.

To look up a variable, the parser compares names with `==`. And since `x` is now a name like any other, it no longer means multiplication:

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

The `String` module has the everyday string operations. Where they can, they return strings that point into the original instead of copying it. Here they pick apart variable definitions written as text, such as `width = 12`:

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

`string_to_int`, from `Basic`, returns three things: the number, whether it worked, and the text that follows the number. The tokenizer uses the third to find where a number token ends.

## Building text

An error message is put together from several pieces: the source line, some spaces, some `^` characters and the message. A `String_Builder` collects pieces like these and turns them into one string at the end, and `print_to_builder` formats into it the way `print` writes to the screen. In the parser, `fail` records the first token that went wrong, and `format_error` shows the source with a `^` under that token:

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

The string that `builder_to_string` returns is a new one that belongs to the caller, who frees it with `free`. If you only need a string briefly, `tprint` formats it into temporary memory, and there is nothing to free.

Errors now show where they happened. Memory is still a problem. Apart from the token array, the calculator never gives any back: every node comes from `New`, every error message from a `String_Builder`, and none of it is freed. One expression leaks only a few hundred bytes, but a calculator that evaluates a line at a time for hours keeps growing. The next chapter fixes that without adding a single `free` to the parser.

More in the reference: [pointers and arrays](../spec/types/arrays.md), [strings and literals](../spec/types/strings.md), and the [String](../../stdlib/String) and [Basic](../../stdlib/Basic) modules.
