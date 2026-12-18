// Ours: the soft long double routines give the x87's bits on the edge-case table
// The x87 add, multiply and divide of `crates/jaic/tests/fixtures/x87-edges.txt`, whose results
// come from the hardware (`crates/jaic/examples/x87_edges_generate.rs`): NaN choice and payloads,
// the default NaN, unsupported encodings, denormals, pseudo-denormals, infinities and the
// extremes. The program takes the table's path and prints how many results differ, so an LLVM
// build (the processor) and a Cranelift build (the soft-numbers routines) both print
// `checked 3888 differ 0` (crates/jaic-cli/tests/native/soft_long_double.rs).
#import "Basic";
#import "File";

Long_Double :: #jaic_type long_double;

Bits :: struct {
    significand: u64;
    sign_exponent: u16;
}

make_value :: (sign_exponent: u16, significand: u64) -> Long_Double {
    value: Long_Double = 0;
    bits := cast(*Bits) *value;
    bits.significand = significand;
    bits.sign_exponent = sign_exponent;

    return value;
}

hex_digit :: (c: u8) -> u64 {
    if c >= #char "a" return cast(u64) (c - #char "a") + 10;
    return cast(u64) (c - #char "0");
}

// Drop one byte from the front of `text`.
advance :: (text: *string) {
    text.data += 1;
    text.count -= 1;
}

// The next word of `text`, skipping blanks; a `#` starts a comment to the end of the line.
next_word :: (text: *string) -> string {
    while text.count > 0 {
        c := text.data[0];

        if c == #char "#" {
            while text.count > 0 && text.data[0] != #char "\n" advance(text);
        } else if c == #char " " || c == #char "\n" {
            advance(text);
        } else {
            break;
        }
    }

    word: string;
    word.data = text.data;

    while text.count > 0 && text.data[0] != #char " " && text.data[0] != #char "\n" {
        word.count += 1;
        advance(text);
    }

    return word;
}

// `exponent:significand`, each in hex.
parse_value :: (word: string) -> Long_Double {
    sign_exponent: u64 = 0;
    significand: u64 = 0;
    seen_colon := false;

    for word {
        if it == #char ":" {
            seen_colon = true;
        } else if seen_colon {
            significand = significand * 16 + hex_digit(it);
        } else {
            sign_exponent = sign_exponent * 16 + hex_digit(it);
        }
    }

    return make_value(cast,no_check(u16) sign_exponent, significand);
}

parse_number :: (word: string) -> s64 {
    n: s64 = 0;

    for word n = n * 10 + cast(s64) (it - #char "0");

    return n;
}

show :: (x: Long_Double) -> string {
    copy := x;
    bits := cast(*Bits) *copy;

    return tprint("%:%", formatInt(bits.sign_exponent, base = 16, minimum_digits = 4), formatInt(bits.significand, base = 16, minimum_digits = 16));
}

main :: () {
    args := get_command_line_arguments();
    text, ok := read_entire_file(args[1]);

    if !ok {
        print("cannot read %\n", args[1]);
        exit(1);
    }

    operands: [..] Long_Double;
    checked := 0;
    differ := 0;

    while text.count > 0 {
        kind := next_word(*text);

        if kind.count == 0 break;

        if kind == "operand" {
            array_add(*operands, parse_value(next_word(*text)));
            continue;
        }

        a := operands[parse_number(next_word(*text))];

        for b: operands {
            want := next_word(*text);
            got: Long_Double;

            if kind == "add" got = a + b;
            else if kind == "mul" got = a * b;
            else got = a / b;

            checked += 1;

            if show(got) != want {
                differ += 1;

                if differ <= 20 print("% % %: got %, hardware %\n", kind, show(a), show(b), show(got), want);
            }
        }
    }

    print("checked % differ %\n", checked, differ);

    if differ != 0 exit(1);
}
