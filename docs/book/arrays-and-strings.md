# Arrays and strings

The calculator's errors are hard to act on at the moment, since they say "not an expression" without saying where. To point at the token that went wrong, a token has to know where it is in the source. Also, `peek_token` tokenizes every token twice, once to look and once to take it. Tokenizing the source once into an array, with each token pointing at its own text inside the source, fixes both and allows error messages that underline the place. Variables arrive too: `width * height` with values supplied by the caller.

Jai has three kinds of array, and a string is a close relative of one of them.

## Fixed arrays

`[N] T` is an array of exactly `N` values of type `T`, stored one after another. `N` must be known when compiling. A literal is written `.[ ... ]`, or `string.[ ... ]` to give the element type when nothing else does, and `.count` is the length:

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

`[] T` is an array view: a pointer to the first element and a count. Any array of `T` turns into one, so a procedure that takes a view works for every length. The parser holds its tokens as a `[] Token` and does not depend on where they are stored:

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

A view does not own its elements. `array_view(b, 1, 2)` looks at two elements of `b`, so changing `tail[0]` changes `b[1]`.

## Resizable arrays

`[..] T` grows as you add to it, which suits tokens, since their number is not known until the source is read. `array_add` appends, `remove` inside a `for` drops the current element, and `array_find` searches:

```jai
#import "Basic";

main :: () {
    tokens: [..] string;
    defer array_free(tokens);

    source := "12+3*4";
    for c, i: source {
        if is_digit(c) && tokens.count > 0 && is_digit(tokens[tokens.count - 1][0]) {
            // Extend the number token before it.
            tokens[tokens.count - 1].count += 1;
        } else {
            array_add(*tokens, string.{ 1, source.data + i });
        }
    }

    print("% tokens: %\n", tokens.count, tokens);
    print("has *: %\n", array_find(tokens, "*"));
}
```

A resizable array allocates memory as it grows, and `array_free` gives it back; `defer` makes sure that happens. [The context and allocators](memory.md) explains where that memory comes from. `array_add` takes `*tokens`, the array's address, because it changes the array itself.

## Strings

A `string` is text as UTF-8 bytes: a count and a pointer, like an array view of `u8`. Indexing gives a byte, and `.count` is the number of bytes, not characters. `==` compares the bytes of two strings.

Because a string is only a count and a pointer, a token's text can point straight into the source with no copy. `string.{ count, data }` builds one from its two members. The example above did that with `string.{ 1, source.data + i }`, and grew `.count` to take in the next digit. Pointing at `it` instead would not work: `it` is a copy of the byte, which the next pass overwrites.

```jai
#import "Basic";

main :: () {
    source := "width * height";

    name := string.{ 5, source.data };
    rest := string.{ source.count - 8, source.data + 8 };

    print("[%] [%]\n", name, rest);
    print("same text as \"width\": %\n", name == "width");
    print("starts at offset %\n", rest.data - source.data);
}
```

Subtracting the source's pointer from a token's pointer gives the token's offset, which is the column an error message needs.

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

`String_Builder` collects text in pieces and turns it into one string at the end. `print_to_builder` formats into it the way `print` writes to the screen. An error message is the source followed by a `^` under the token at fault:

```jai
#import "Basic";

main :: () {
    source := "width * depth";
    at := string.{ 5, source.data + 8 }; // the token `depth`

    builder: String_Builder;
    print_to_builder(*builder, "  %\n  ", source);
    for 1..at.data - source.data append(*builder, " ");
    for 1..at.count append(*builder, "^");
    append(*builder, " unknown name");

    message := builder_to_string(*builder);
    defer free(message);

    print("%\n", message);
}
```

`builder_to_string` copies the pieces into a new string that belongs to the caller, hence the `free`. For a short-lived string, `tprint` formats straight into temporary memory that needs no `free`.

## The calculator so far

`tokenize` reads the whole source into a `[..] Token`, each token with its `text` pointing into the source. The `Parser` walks a `[] Token` with an index, so `peek` is an array read. A name is looked up among the caller's variables with `==`. Errors record the first token at fault, and `format_error` underlines it. Now that names exist, `x` is a name like any other, so it no longer means multiplication:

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

Errors now show where they happened. The program still never gives memory back: every node comes from `New`, every error message from a `String_Builder`, and none of it is freed. One expression leaks a few hundred bytes, and a calculator that evaluates a line at a time for hours leaks without end. The next chapter fixes that without a single `free` in the parser.

More in the reference: [pointers and arrays](../language/pointers-and-arrays.md), [strings and literals](../language/strings-and-literals.md), and the [String](../../stdlib/String) and [Basic](../../stdlib/Basic) modules.
