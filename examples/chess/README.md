# Chess

Chess against the computer in a terminal: all the rules, an alpha-beta opponent that searches on several threads, undo and hints.

```sh
jaic examples/chess/main.jai -exe chess -O2
./chess                       # you play White; type moves like e2e4
./chess --colour black -d 5
./chess --self-play 10        # the computer plays both sides
(cd examples/chess && jacket test)
```

## Files

| Where | What |
| --- | --- |
| [chess/board.jai](chess/board.jai) | `#run` building the Zobrist tables while the program compiles, `enum_flags`, an `operator ==` |
| [chess/moves.jai](chess/moves.jai) | a `for_expansion`, so that `for list` walks a move list; `#complete` over an enum |
| [chess/search.jai](chess/search.jai) | `Thread_Group`, `Hash_Table`, alpha-beta with a transposition table |
| [main.jai](main.jai) | a command line from a struct with `Extensions/Args` |
| [tests/](tests) | `jacket test`: published move counts (perft), and that threads do not change the answer |
