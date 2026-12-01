# Locked folders

`tools/lockdown/` locks a folder so only the binaries in one of its folders can read it. Nothing else running as you can: not your shell, not tools or agents, not programs those binaries write and you run later. It is a one-time setup run with `sudo` on macOS and Linux, and from an elevated prompt on Windows ([below](#windows)).

## Recipes

```sh
just lockdown setup FOLDER [--bin BIN] [--account _name] [--move]   # calls sudo
just lockdown status
just lockdown unlock FOLDER
just locked FILE.jai [--read PATH,PATH] [-- PROGRAM-ARGS]
just compare SET... [--mode run] [--b BIN] [--out DIR] [--jobs N]
```

- `setup` and `unlock` run `lockdown.py lock` and `unlock` through `sudo` (on Windows, from an elevated prompt) and print the locked compiler.
- `locked` copies FILE into a scratch folder under `/private/tmp` (or `/tmp`), links FILE's siblings beside it, builds it with the locked compiler and runs the result. Both steps are sandboxed; the program runs as you and can't read `FOLDER`. It prints the compiler's and the program's output straight to the terminal, in colour, and the exit status, and exits with that status. `--read` adds paths both steps may read.
- `compare` runs [`compare_compilers.py`](testing.md#comparing-two-compilers) with A = the locked compiler and B = `target/release/jaic` (built first; `--b` names another), `--sandbox`, `--expected tests/compiler/divergences/expected.json` when that file exists ([divergences](testing.md#divergences)), and `--out` under the shared temporary folder (default `compare-$USER`). When B is that jaic, it gets `JAIC_STDLIB` set to the checkout's `stdlib/`. For one file it first builds and runs it with A, then with B, each printing straight to the terminal (full output, in colour), then shows the verdict and a coloured unified diff from A's output to B's: stdout, stderr, then the exit status. In the diff, paths are `FILE` and colour is stripped, so the two runs compare line by line; a failed compile shows its first error.
- The locked compiler is `LOCKED_COMPILER` when set, otherwise the first launcher (by name) of the only locked folder. With several locked folders, set `LOCKED_COMPILER`.

The logic is in `tools/lockdown/workflow.py`; `tools/lockdown/test_workflow.py` covers its argument handling.

## What locking does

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

`tools/bench/sandbox.py` treats a set-user-ID binary owned by another account as a launcher (`is_launcher`). A sandboxed process cannot start one, so the bench passes the paths its sandbox would allow as launcher options. The launcher writes as the account, so a run with one keeps its scratch under `/private/tmp` with umask `0` (`share_with_launchers`). For `tools/differential/compare_compilers.py`, `--out` must be a folder every account can open. See [benchmarks](benchmarks.md#measurements-and-subcommands).

## Changing it

- `launcher.c` holds the sandbox rules for both platforms. Keep them in step with `Sandbox.seatbelt_profile` and `Sandbox.bwrap_arguments` in `tools/bench/sandbox.py`.
- `FOLDER` and `BINARY` are compiled into each launcher. Moving `FOLDER` means locking it again.
- `tools/lockdown/test_winlock.py` builds the broker and launcher and runs `cmd.exe` through them with the broker in console mode (`broker.exe --console ACCOUNT CONFIG`: you are the account). It covers output, exit codes, reads, writes, the network and the overlap check; it cannot check that only the service reads `FOLDER`.
- `tools/bench/test_sandbox.py` (`LauncherProgramTests`) builds the launcher for a fake folder and checks its reads and writes. It runs as you, not set-user-ID, and on macOS only.

## Limits

- **External drives on macOS.** An account that never logs in can't be granted the Removable Volumes privacy permission, so it can't read an external drive. `lock` refuses a folder on one; `--move` moves it to `/usr/local/lockdown/ACCOUNT/` first (with `BIN` inside `FOLDER`). External volumes also mount `nosuid`, which is why launchers live on the internal disk.
- **Ownership on macOS.** A volume ignores permissions until `sudo diskutil enableOwnership MOUNT` (internal disks have it on). `lock` checks.
- **What the binary does.** A launcher keeps everything else out of `FOLDER`; it doesn't limit the binary. A compiler's compile-time code runs inside it, as the account, so it can read `FOLDER` and write what it read to a write path.
- **Linux** relies on `/usr/bin/bwrap` and unprivileged user namespaces. It is not covered by the tests.

## Windows

Windows has no set-user-ID, so a service does what the launcher does elsewhere. Run from an elevated prompt (`--move` does not apply):

```powershell
python tools\lockdown\lockdown.py lock C:\tool --bin bin
python tools\lockdown\lockdown.py status
python tools\lockdown\lockdown.py unlock C:\tool
```

`lock`:

1. Builds `broker_win.c` and `launcher_win.c` with the Visual Studio C++ tools (found with `vswhere`).
2. Installs the broker as the service `lockdown-ACCOUNT`, running as its own virtual account `NT SERVICE\lockdown-ACCOUNT`: no password, no sign-in, nothing in the user list.
3. Makes that account the owner of `FOLDER` and removes inherited permissions, so only SYSTEM, the service and two AppContainers (`lockdown.ACCOUNT`, and `.lo` with loopback) are listed. Your shell, tools and agents cannot read it. An administrator can take ownership, as root can elsewhere.
4. Copies the launcher to `%ProgramFiles%\lockdown\ACCOUNT\launchers\NAME.exe` for every `.exe` in `BIN`. Program Files is writable only by administrators; `is_launcher` relies on that.

A launcher takes the same arguments as on macOS (`--read=PATH`, `--write=PATH`, `--loopback`, then `--` and the binary's arguments) and sends them, its environment and its working folder over the pipe `\\.\pipe\lockdown-ACCOUNT`, which only you and the service can open. The broker:

1. Resolves and grants every path **as you** (it impersonates the pipe's client), so it grants only what you could. The service account and the container get read access to a read path; they and you get full control of a write path, so you can remove what the binary makes. A missing read path is left out, a write path must exist, and one overlapping `FOLDER` is refused.
2. Starts the binary as the service account in the container, in a job that ends when the launcher goes away: no network (loopback with `--loopback`), the system readable, `FOLDER` and the granted paths readable, writes only to the write paths.
3. Sends its output and exit code back. The binary's standard input is empty.

Grants stay until `unlock`, which removes them (the broker lists them in `%ProgramData%\lockdown\ACCOUNT\grants.txt`), stops and deletes the service, gives `FOLDER` back to you with inherited permissions and removes the launchers.

Checking a real lock (the tests cannot, since they run as you):

```powershell
python tools\lockdown\lockdown.py status
Get-Content C:\tool\somefile
& "$env:ProgramFiles\lockdown\_tool\launchers\tool.exe" --write=$env:TEMP\run -- main.jai -exe main
```

The read is denied; the launcher builds.

Windows specifics:

- A launcher exits with 70 when it cannot reach the service: check `status`, and that the user who locked is the one running it.
- Peak memory and CPU of a timed run are the launcher's, not the binary's: the binary lives in the service's job. Wall time includes the pipe round trip (a few milliseconds).
- A container that only has a file grant cannot list the folder around it, so a program that enumerates it (`cmd /c type FILE`) is denied; grant the folder.
- The working folder must be readable by the container: a granted path or a system folder.
- Loopback needs the container exempted from the loopback block: `lock` does it with `CheckNetIsolation` and `unlock` undoes it.

## What it needs

`cc`, `sandbox-exec` (macOS) or `bwrap` (Linux), `dscl` and `diskutil` (macOS) or `useradd` and `userdel` (Linux); on Windows the Visual Studio C++ tools, `sc`, `icacls`, `takeown` and `CheckNetIsolation`. Python 3.11+ with the standard library only.
