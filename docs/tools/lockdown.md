# Locked folders

`tools/lockdown/` locks a folder so only the binaries in one of its folders can read it. Nothing else running as you can: not your shell, not tools or agents, not programs those binaries write and you run later. It is a one-time setup run with `sudo`, on macOS and Linux.

## How it works

```sh
sudo python3 tools/lockdown/lockdown.py lock FOLDER [--bin BIN] [--account _name] [--move]
sudo python3 tools/lockdown/lockdown.py unlock FOLDER [--account _name]
python3 tools/lockdown/lockdown.py status
```

`lock`:

1. Creates a hidden system account (default: `_` and the folder name) with no shell and no home.
2. Makes the account own `FOLDER`, mode `700` throughout. Only the account and root can read it.
3. For every native executable in `BIN` (default `FOLDER/bin`; a relative `BIN` is inside `FOLDER`; links are skipped), builds `launcher.c` and installs it at `/usr/local/libexec/lockdown/ACCOUNT/NAME`, owned by the account, mode `4711`: anyone can run it, nobody else can read it, and it runs as the account (set-user-ID).
4. Prints each launcher. Use the launcher wherever the binary was used.

A launcher, when run:

1. Resolves its `--read=PATH` and `--write=PATH` options with the caller's rights.
2. Drops the caller's identity for good (real, effective and saved IDs become the account).
3. Refuses a write path that overlaps `FOLDER`, or one the account cannot write.
4. Runs the binary in a sandbox: no network (`--loopback` keeps loopback), reads of system folders, `FOLDER` and the read paths, writes only to the write paths. macOS uses Seatbelt (`sandbox-exec`), Linux bubblewrap (`/usr/bin/bwrap`).

Without options before `--`, every argument goes to the binary and nothing is writable:

```sh
launcher --read=/opt/homebrew --write=/private/tmp/run -- main.jai -exe main
launcher -version
```

`unlock` gives `FOLDER` back to the user who ran `sudo` (`u+rwX,go+rX`; the original modes are not kept), removes the launchers and deletes the account. `status` lists the launchers.

## Using it with the bench tools

`tools/bench/sandbox.py` treats a set-user-ID binary owned by another account as a launcher (`is_launcher`). A sandboxed process cannot start one, so the bench passes the paths its sandbox would allow as launcher options. The launcher writes as the account, so a run with one keeps its scratch under `/private/tmp` with umask `0` (`share_with_launchers`). For `tools/differential/compare_compilers.py`, `--out` must be a folder every account can open. See [benchmarks](benchmarks.md#how-it-works).

## How to change it

- `launcher.c` holds the sandbox rules for both platforms. Keep them in step with `Sandbox.seatbelt_profile` and `Sandbox.bwrap_arguments` in `tools/bench/sandbox.py`.
- `FOLDER` and `BINARY` are compiled into each launcher. Moving `FOLDER` means locking it again.
- `tools/bench/test_sandbox.py` (`LauncherProgramTests`) builds the launcher for a fake folder and checks its reads and writes. It runs as you, not set-user-ID, and on macOS only.

## Gotchas

- **External drives on macOS.** An account that never logs in can't be granted the Removable Volumes privacy permission, so it can't read an external drive. `lock` refuses a folder on one; `--move` moves it to `/usr/local/lockdown/ACCOUNT/` first (with `BIN` inside `FOLDER`). External volumes also mount `nosuid`, which is why launchers live on the internal disk.
- **Ownership on macOS.** A volume ignores permissions until `sudo diskutil enableOwnership MOUNT` (internal disks have it on). `lock` checks.
- **What the binary does.** A launcher keeps everything else out of `FOLDER`; it doesn't limit the binary. A compiler's compile-time code runs inside it, as the account, so it can read `FOLDER` and write what it read to a write path.
- **Linux** relies on `/usr/bin/bwrap` and unprivileged user namespaces. It is not covered by the tests.
- **Windows** has no set-user-ID. `lockdown.py` exits there.

## Dependencies

`cc`, `sandbox-exec` (macOS) or `bwrap` (Linux), `dscl` and `diskutil` (macOS) or `useradd` and `userdel` (Linux), Python 3.11+ with the standard library only.
