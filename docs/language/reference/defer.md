# defer

The `defer` statement and when deferred code runs.

`defer` runs its statement when the scope where it is declared ends. [@valigo-2026-05-19-world-not-ready-jai, 0:23:38]

Multiple deferred statements run in reverse order, with the innermost defer running first. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:15:09]

A `defer` inside a loop runs when its scope exits, including when control leaves through `return`. [@reddit-2024-05-06-question-about-defer-from-newbie-l2tkjr2] [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 1:04:30]

A defer introduced by a macro applies to the scope where the expanded body is substituted. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:16:00]

## Examples

A deferred expression can update a value at the end of each loop iteration. [@reddit-2024-05-06-question-about-defer-from-newbie-l2tkjr2]

```jai
i:=0;
while true {
  defer i += 1;
  print("%, ", i);
}
```

A defer can schedule cleanup after an operation. [@jblow-2016-03-04-demo-code-modification, 1:18:04]

```jai
Prof_Begin(...);
defer Prof_End(...);
```
