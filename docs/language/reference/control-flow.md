# Control flow

`if`, `ifx`, `switch`, `while`, `goto`, `break`, `continue` and `assert`.

## Conditional statements

- `if` accepts one statement after `then` as its conditional body. [@reddit-98]
- An `if` block can contain multiple statements. [@stream-archives-57, 1:30:39]
- Jai does not allow a declaration inside an `if` condition. [@reddit-35]

## Conditional expressions

- `ifx` is an expression conditional that selects a value using `then` and `else`. [@community-videos-3, 2:11:07]
- The `then` and `else` expressions of an `ifx` must have matching types, with implicit casts applied as needed. [@community-videos-3, 2:11:25]
- An `ifx` expression can be used without assigning its result to a variable. [@community-videos-3, 2:13:04]
- In block form, the last statement in each `then` or `else` block provides that block’s value. [@community-videos-3, 2:13:37]

## Loops and jumps

- Jai does not currently have `goto`. [@jblow-streams-8, 1:47:43]
- A `while` condition can declare a variable that can be named as the loop iterator and targeted by `break`. [@reddit-36]
- A `break` statement can name an enclosing loop to exit that loop. [@reddit-91]
- Switch cases break by default, and `through` can be used to fall through to the next case. [@community-videos-9, 0:14:46]
- The compiler rejects `break` outside a loop. [@stream-archives-65, 3:03:13]

## Assertions

- A compile-time assertion can report an error when its condition fails. [@stream-archives-76, 2:33:31]
