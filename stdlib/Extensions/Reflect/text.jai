// Reading single values and wording what is wrong with them.

#scope_module

Integer_Text :: struct {
    magnitude: u64;
    negative: bool;
    overflow: bool;
}

// A whole number: decimal, `0x` or `0b`, with `_` between digits and an optional `-`.
parse_integer :: (text: string) -> value: Integer_Text, ok: bool {
    value: Integer_Text;
    at := 0;

    if at < text.count && text[at] == #char "-" {
        value.negative = true;
        at += 1;
    }

    base: u64 = 10;

    if at + 1 < text.count && text[at] == #char "0" {
        if lowered(text[at + 1]) == #char "x" base = 16;
        if lowered(text[at + 1]) == #char "b" base = 2;
        if base != 10 at += 2;
    }

    if at >= text.count || text[at] == #char "_" return value, false;

    while at < text.count {
        c := lowered(text[at]);

        at += 1;

        if c == #char "_" continue;

        digit: u64;

        if c >= #char "0" && c <= #char "9" digit = c - #char "0";
        else if c >= #char "a" && c <= #char "f" digit = c - #char "a" + 10;
        else return value, false;

        if digit >= base return value, false;
        if value.magnitude > (0xffff_ffff_ffff_ffff - digit) / base value.overflow = true;
        else value.magnitude = value.magnitude * base + digit;
    }

    return value, true;
}

// A number with a fraction or an exponent, or a whole one.
parse_float :: (text: string) -> value: float64, ok: bool {
    integer, is_integer := parse_integer(text);

    if is_integer && !integer.overflow {
        value := cast(float64) integer.magnitude;

        if integer.negative value = -value;

        return value, true;
    }

    if !text.count return 0, false;

    first := text[0];

    if !(first == #char "-" || first == #char "." || (first >= #char "0" && first <= #char "9")) return 0, false;

    digits := copy_temporary_string(text);
    kept := 0;

    for 0..digits.count - 1 if digits[it] != #char "_" {
        digits[kept] = digits[it];
        kept += 1;
    }

    digits.count = kept;
    value, success, rest := string_to_float64(digits);

    return value, success && !rest.count;
}

// A quoted string as the language reads it. Text with no escape is a slice of `text`; otherwise
// the result is allocated with `context.allocator`. An unclosed quote cannot reach here.
unquote :: (text: string) -> value: string, problem: string {
    inside := slice(text, 1, text.count - 2);
    escaped := false;

    for inside if it == #char "\\" escaped = true;

    if !escaped return inside, "";

    builder: String_Builder;

    defer free_buffers(*builder); // `builder_to_string` keeps them
    at := 0;

    while at < inside.count {
        c := inside[at];

        at += 1;

        if c != #char "\\" {
            append(*builder, c);
            continue;
        }

        problem := read_escape(inside, *at, *builder);

        if problem return inside, problem;
    }

    return builder_to_string(*builder), "";
}

// The candidate nearest to `word`, or "" when none is near. Case and `_` are not looked at.
suggest :: (word: string, candidates: [] string) -> string {
    // One or two letters are near everything.
    if word.count < 3 return "";

    best := "";
    best_distance := max(1, word.count / 3) + 1;

    if word.count > 3 best_distance = max(best_distance, 3);

    for candidates {
        distance := edit_distance(word, it);

        if distance < best_distance {
            best_distance = distance;
            best = it;
        }
    }

    return best;
}

// The letters to add, drop, change or swap with a neighbour to turn `a` into `b`.
edit_distance :: (a: string, b: string) -> int {
    a := folded(a);
    b := folded(b);

    width := b.count + 1;
    cells := NewArray((a.count + 1) * width, int,, temp);

    for 0..a.count cells[it * width] = it;
    for 0..b.count cells[it] = it;

    for i: 1..a.count for j : 1..b.count {
        cost := ifx a[i - 1] == b[j - 1] then 0 else 1;
        best := min(min(cells[(i - 1) * width + j] + 1, cells[i * width + j - 1] + 1), cells[(i - 1) * width + j - 1] + cost);

        if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
            best = min(best, cells[(i - 2) * width + j - 2] + 1);
        }

        cells[i * width + j] = best;
    }

    return cells[a.count * width + b.count];
}

// How many bytes of `name` count in comparing it: all but `_`.
letters :: (name: string) -> int {
    count := 0;

    for name if it != #char "_" count += 1;

    return count;
}

#scope_file

folded :: (name: string) -> string {
    out := alloc_string(name.count,, temp);
    kept := 0;

    for 0..name.count - 1 if name[it] != #char "_" {
        out[kept] = lowered(name[it]);
        kept += 1;
    }

    out.count = kept;

    return out;
}
