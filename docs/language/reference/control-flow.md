# Control flow

`if`, `ifx`, `switch`, `while`, `goto`, `break`, `continue` and `assert`.

## Conditional statements

- `if` accepts one statement after `then` as its conditional body. [@reddit-2026-07-10-another-jai-ls-formatter-syntaxhighlight-owsutbo]
- An `if` block can contain multiple statements. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 1:30:39]
- Jai does not allow a declaration inside an `if` condition. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycska]

## Conditional expressions

- `ifx` is an expression conditional that selects a value using `then` and `else`. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:07]
- The `then` and `else` expressions of an `ifx` must have matching types, with implicit casts applied as needed. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:25]
- An `ifx` expression can be used without assigning its result to a variable. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:04]
- In block form, the last statement in each `then` or `else` block provides that block’s value. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:37]

## Loops and jumps

- Jai does not currently have `goto`. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:47:43]
- A `while` condition can declare a variable that can be named as the loop iterator and targeted by `break`. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycx8x]
- A `break` statement can name an enclosing loop to exit that loop. [@reddit-2026-05-06-why-jai-wont-have-goto-okc0vbv]
- Switch cases break by default, and `through` can be used to fall through to the next case. [@valigo-2026-06-16-power-simplicity-jai, 0:14:46]
- The compiler rejects `break` outside a loop. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:03:13]

## Assertions

- A compile-time assertion can report an error when its condition fails. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:33:31]
