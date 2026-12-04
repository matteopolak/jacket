# defer

The `defer` statement and when deferred code runs.

`defer` runs its statement when the scope where it is declared ends. [@community-videos-4, 0:23:38]

Multiple deferred statements run in reverse order, with the innermost defer running first. [@stream-archives-64, 1:15:09]

A `defer` inside a loop runs when its scope exits, including when control leaves through `return`. [@reddit-52] [@stream-archives-19, 1:04:30]

A defer introduced by a macro applies to the scope where the expanded body is substituted. [@stream-archives-64, 1:16:00]

## Examples

A deferred expression can update a value at the end of each loop iteration. [@reddit-52]

```jai
i:=0;
while true {
  defer i += 1;
  print("%, ", i);
}
```

A defer can schedule cleanup after an operation. [@jblow-talks-1, 1:18:04]

```jai
Prof_Begin(...);
defer Prof_End(...);
```
