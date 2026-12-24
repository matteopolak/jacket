# Running code while compiling

These three lines now sit at the bottom of the calculator's module, and they're tests that run during compilation:

```jai fragment program=../examples/compile-time/calc/modules/Calc/module.jai
// Checked while compiling: a change that breaks one of these stops the build.
#assert #run calculate("2 + 3 * 4", .[], .[]) == 14;
#assert #run calculate("2 ^ 3 ^ 2", .[], .[]) == 512;
#assert #run calculate("max($1, 5) - abs(0 - 3)", .[], .[9]) == 6;
```

The calculator being tested is the same code that ships in the program, tokenizer, tree, allocations and all. There's no smaller dialect for compile time.

## `#run`

`#run` evaluates an expression or a call while the program is being compiled. Where a value is expected, the result becomes a constant in the program, which is a convenient way to build a table that would be tedious to type and wasteful to recompute:

```jai
#import "Basic";

factorial :: (n: int) -> u64 {
    result: u64 = 1;
    for 1..n result *= xx it;
    return result;
}

TWENTY :: #run factorial(20);

FACTORIALS :: #run -> [8] u64 {
    table: [8] u64;
    for * table it.* = factorial(it_index);
    return table;
}

#run print("this line appears while compiling\n");

main :: () {
    print("%\n%\n", TWENTY, FACTORIALS);
}
```

The second form takes a block with a return type, for when the computation doesn't deserve a name. And `#run` standing on its own at the top level, as with that `print`, does something during the build without producing a value. Compile-time code can call nearly anything, including procedures that read files, so a build can depend on whatever you like, for better or worse.

Each `#run` starts with empty [temporary storage](memory.md). What an earlier one allocated there stays valid until the build ends, but `reset_temporary_storage` and marks only reach what the same `#run` allocated. A `#run` that another one needs while it runs starts with the [context](memory.md) the outer one started with, so a constant is the same whichever code asks for it first.

When you build for another system, a plain `#run` describes that system and can call less. `#run,host` describes and uses your machine instead ([compile-time code in a cross build](other-targets.md#compile-time-code-in-a-cross-build)).

## `#assert`

`#assert` stops the build when a constant condition is false, with an optional message:

```jai compile_fail
#import "Basic";

price :: (nights: int) -> int {
    return nights * 80;
}

#assert #run price(3) == 200, "three nights should cost 200";

main :: () {
    print("%\n", price(3));
}
```

Besides testing results, as above, it's a good place to write down assumptions about layout, such as `#assert size_of(Header) == 16;` above code that writes a file format.

## `#if`

`#if` is an `if` that's decided while compiling. Only the chosen branch becomes part of the program, and the other doesn't even need to make sense, which lets one file hold code for platforms that lack each other's procedures. It works among declarations at the top level as well as inside procedures. It also has a case form like the switch from [chapter 4](control-flow.md), with `case;` and `#through;`:

```jai
#import "Basic";

#if OS == {
    case .WINDOWS;
        NEWLINE :: "\r\n";
    case;
        NEWLINE :: "\n";
}

VERBOSE :: false;

main :: () {
    print("built for %%", OS, NEWLINE);
    #if VERBOSE print(a_name_that_does_not_exist);
}
```

## `#insert`

`#insert` compiles a string as though it had been written at that spot, and combined with `#run`, the string can be computed. The calculator's table of builtin functions repeated each name twice, once as a string and once in the procedure's name, so now a list of names is all that's written by hand:

```jai fragment program=../examples/compile-time/calc/modules/Calc/evaluate.jai
// Each name needs a procedure called builtin_<name>.
FUNCTION_NAMES :: string.["max", "min", "abs"];

#insert #run function_table();

function_table :: () -> string {
    builder: String_Builder;

    append(*builder, "FUNCTIONS :: Function.[\n");
    for FUNCTION_NAMES print_to_builder(*builder, "    .{ \"%1\", builtin_%1 },\n", it);
    append(*builder, "];\n");

    return builder_to_string(*builder);
}
```

`function_table` returns ordinary source text, beginning `FUNCTIONS :: Function.[`, and `%1` puts the same argument in both places. When generated code goes wrong, the compiler's error points into the generated text, so it pays to keep it as simple as you can and leave the logic in normal procedures that the text calls.

Besides strings, `#insert` takes a `Code` value, a piece of syntax that was parsed where it was written and compiles wherever it is inserted:

```jai
#import "Basic";

main :: () {
    total := 0;
    step :: #code total += 2;

    #insert step;
    #insert step;
    #insert "total *= 10;";

    print("%\n", total);
}
```

## The whole program

Nothing about using the module has changed, so this chapter's version prints what the last one did:

```console cwd=../examples/compile-time/calc
$ jacket run main.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 40 ms   39%
  compile-time code        2.0 ms    2%
  prepare output           8.2 ms    8%
  codegen                   19 ms   19%  cranelift 0.134.4 · 10 threads
  link                      33 ms   32%  ld 27106.1 (Apple)
  output                 target/out/host/debug/main
✓ built debug [unoptimized] in 0.11 s
  running    target/out/host/debug/main
$1 = 14
$2 = 2.5
$3 = 11.5
$4 = 35
  2 * (3 +
          ^ expected a number
  depth + 1
  ^^^^^ unknown name
((14 + 2.5) / 3)
  14 + 2.5 -> 16.5
  16.5 / 3 -> 5.5
= 5.5
history, newest first:
  $4 = 35
  $3 = 11.5
  $2 = 2.5
  $1 = 14
```

The same machinery can also reach into the build itself, to decide what gets compiled and with which options, and to look over every declaration as it goes by. A program that does that is a metaprogram, and [chapter 13](metaprograms.md) builds one. [Compile-time execution](../spec/compile-time/compile-time-execution.md) in the reference lists what a `#run` can and can't do.
