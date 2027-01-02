# Compile-time limits and costs

The language server and `jailint` run your program's `#run` code and build programs to check it, so they limit how long it may run. `jaic` has a limit too, to stop a loop that never ends. The program itself is never limited.

```sh
jaic main.jai -profile_runs     # which #run costs the most
jaic main.jai -run_budget 0     # no limit
```

## The limits

- **Step budget.** Each top-level evaluation may take a number of steps (loop iterations and calls; a call to an `inline` procedure is not counted). Past it, the compile fails at the directive that started the evaluation.
- **Time limit.** The editor and `jailint` can also stop a whole check after a number of seconds. It is off unless you set it, so that results do not depend on how busy your machine is.

When a check is stopped, you get one notice that the results are partial, and no errors that the unfinished code could still have resolved. When a build program fails or is stopped, you see its own error, and the programs it would have built are not checked. Syntax errors always show.

The editor runs compile-time code only in a trusted workspace. There it may read the environment and start programs, each for at most five seconds, and setting `jacket.compileTime.runInEditor` to `false` stops that ([workspace trust](../editors/workspace-trust.md)).

## Finding slow compile-time code

`-profile_runs` lists the evaluations in your own files by steps and time, then the standard library's total. In the editor, a lens above each expensive evaluation shows its cost, and clicking it lists them all ([language server](../editors/language-server.md)).

## Settings

| Where | Setting | Default |
| --- | --- | --- |
| `jaic` | `-run_budget <steps>` | 1000000000 steps; `0` for none |
| VS Code | `jacket.compileTime.evaluationBudget` | 100000000 steps; `0` for none |
| VS Code | `jacket.compileTime.checkTimeLimit` | `0`, no limit; seconds |
| VS Code | `jacket.compileTime.costLensSteps` | 1000000 |
| Neovim | `compile_time.evaluation_budget`, `check_time_limit`, `cost_lens_steps` | as above |
| `jailint` | `--compile-time-budget <steps>`, `--check-time-limit <seconds>` | 100000000 steps; no time limit |
| environment | `JACKET_CHECK_TIME_LIMIT` | unset; seconds |

VS Code reads these from your user settings, not from a workspace's. Other editors send them in `initializationOptions` or the `jai` section of `didChangeConfiguration`.
