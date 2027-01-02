# Update notice

`jacket` and `jailsp` tell you when there is a newer release.

```text
  update     jacket 0.43.0 is available (you have 0.42.0); run `jacket upgrade`
```

`jacket` prints this on standard error after a command (`jacket run` prints it before starting your program), at most once a day for each release. `jailsp` says it once per editor session. Neither waits for the network: a background process asks GitHub, at most every six hours, and the next command shows the answer. It uses `curl`, honouring `HTTPS_PROXY` and `GITHUB_TOKEN`.

## Turning it off

Set `JACKET_NO_UPDATE_CHECK` to anything. Nothing is looked up or shown when `CI` is set, or by `jacket` when standard error is not a terminal. The answer is cached in `jacket/update-check` in your cache folder, and deleting it forces a new lookup.

## In editors

The VS Code extension and the Neovim plugin show the notice their own way. If they downloaded the toolchain, they tell you to update the plugin, since `jacket upgrade` would not apply.

An editor can ask for the notification `jai/updateAvailable` (`latest`, `current`, `message`) in place of a pop-up message by setting `initializationOptions.handlesUpdates`.
