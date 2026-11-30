# Arrays and strings

Most programs deal with many values of one kind: scores, pixels, lines of a file. Jai has three kinds of array for that, and a string is a close relative of one of them. This chapter goes through all four, and ends with building text a piece at a time.

## Fixed arrays

`[N] T` is an array of exactly `N` values of type `T`, stored one after another. `N` must be known when compiling. A literal is written `.[ ... ]`, and `.count` is the length:

```jai
#import "Basic";

main :: () {
    scores: [5] int = .[90, 72, 85, 64, 100];

    total := 0;

    for scores total += it;

    print("% scores, average %\n", scores.count, total / scores.count);
    print("first %, last %\n", scores[0], scores[scores.count - 1]);
}
```

`for` over an array gives each element as `it` and its position as `it_index`. Indices start at 0.

Reading outside the array is caught. In a debug build every index is checked, and a bad one stops the program with a message that names the index and the length:

```jai should_fail
#import "Basic";

main :: () {
    scores := int.[90, 72, 85];
    i := 3;
    print("%\n", scores[i]);
}
```

`int.[90, 72, 85]` is a literal that names its element type, for when nothing else does.

`for` copies each element into `it`. To change the elements, loop over pointers with `for *`, and `it.*` is then the element itself:

```jai
#import "Basic";

main :: () {
    prices := float.[1.5, 2.25, 10];
    for *prices it.* *= 1.1;
    print("%\n", prices);
}
```

## Array views

A procedure that takes `[5] int` only accepts arrays of exactly five. `[] int` is an array view: a pointer to the first element and a count. Any array of `int` turns into one, so a procedure taking a view works for every length:

```jai
#import "Basic";

largest :: (values: [] int) -> int {
    best := values[0];
    for values if it > best best = it;
    return best;
}

main :: () {
    a := int.[3, 9, 4];
    b := int.[12, 7, 30, 2, 18];

    print("% %\n", largest(a), largest(b));

    middle := array_view(b, 1, 3);

    print("% has largest %\n", middle, largest(middle));
}
```

A view does not own its elements. `array_view(b, 1, 3)` looks at three elements of `b`, so changing `middle[0]` changes `b[1]`.

## Resizable arrays

`[..] T` grows as you add to it. `array_add` appends, `remove` inside a `for` drops the current element, and `array_find` searches:

```jai
#import "Basic";

main :: () {
    todo: [..] string;

    defer array_free(todo);

    array_add(*todo, "write chapter");
    array_add(*todo, "run examples");
    array_add(*todo, "fix typos");

    for todo if it == "run examples" remove it;

    print("% left: %\n", todo.count, todo);
    print("has typos: %\n", array_find(todo, "fix typos"));
}
```

A resizable array allocates memory as it grows, and `array_free` gives it back; `defer` makes sure that happens. [Memory and allocators](memory.md) explains where that memory comes from. `array_add` takes `*todo`, the array's address, because it changes the array itself. `remove` swaps the last element into the hole, so it does not keep the order; `array_ordered_remove_by_index` does.

## Strings

A `string` is text as UTF-8 bytes: a count and a pointer, like an array view of `u8`. Indexing gives a byte, and `.count` is the number of bytes, not characters:

```jai
#import "Basic";

main :: () {
    word := "naïve";
    print("% bytes\n", word.count);
    print("first byte %, which is %\n", word[0], "n");
    print("same text: %\n", word == "naïve");
}
```

`ï` takes two bytes in UTF-8, so the five letters are six bytes. `==` compares the bytes of two strings.

The `String` module has the everyday operations. Each returns a string that points into the original where it can, so no text is copied:

```jai
#import "Basic";
#import "String";

main :: () {
    line := "  name = Ada Lovelace  ";
    found, key, value := split_from_left(line, #char "=");

    print("found: %\n", found);
    print("key: [%]\n", trim(key));
    print("value: [%]\n", trim(value));
    print("starts with Ada: %\n", starts_with(trim(value), "Ada"));
}
```

`split` cuts a string at every separator and returns the pieces in an array, and `join` puts them back together:

```jai
#import "Basic";
#import "String";

main :: () {
    words := split("the quick brown fox", " ");
    print("% words: %\n", words.count, words);
    print("%\n", join(..words, separator = "_"));
}
```

`..words` passes the array's elements as separate arguments to `join`, which takes any number of strings.

## Building text

`String_Builder` collects text in pieces and turns it into one string at the end. `print_to_builder` formats into it the way `print` writes to the screen:

```jai
#import "Basic";

main :: () {
    builder: String_Builder;

    append(*builder, "Squares:");
    for 1..5 print_to_builder(*builder, " %", it * it);

    text := builder_to_string(*builder);

    defer free(text);

    print("%\n", text);
}
```

`builder_to_string` copies the pieces into a new string that belongs to the caller, hence the `free`. For a short-lived string, `tprint("Squares: %", ...)` formats straight into temporary memory that needs no `free`. The next chapter is about exactly this: who owns memory, and when it goes away.

More in the reference: [pointers and arrays](../language/pointers-and-arrays.md), [strings and literals](../language/strings-and-literals.md), and the [String](../../stdlib/String) and [Basic](../../stdlib/Basic) modules.
