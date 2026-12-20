# Sanitizers and Miri on the compiler

The compiler's own Rust code under AddressSanitizer, ThreadSanitizer and Miri. This is separate from [`jaic -sanitize`](../../targets/sanitizers.md), which instruments the programs jaic compiles. The compiler is safe Rust except a few modules ([unsafe code](unsafe-code.md)); these find what the type system can't.

## The weekly workflow

`.github/workflows/sanitizers.yml` runs weekly and by dispatch:

| Job | Runs |
| --- | --- |
| `address`, `thread` | `cargo test -Zbuild-std --target x86_64-unknown-linux-gnu` for `jaic`, `jai-language-server`, `jailint` and `jacket-config` with `RUSTFLAGS=-Zsanitizer=...`. `-Zbuild-std` instruments the standard library too. |
| `address` (second step) | the same for `jaic-cli --test native`; the built programs themselves are not sanitized |
| `miri` | `tools/ci/run_miri.py`: `cargo miri nextest run --profile miri --lib` on every test of `jaic`, `jaic-syntax`, `jai-language-server`, `jailint` and `jacket-config` (the crates the sanitizer jobs test) except those its `SKIP` table names |

- ThreadSanitizer covers the parallel parse (`jaic::pool`), the interpreter's threads and the language server worker.
- `handle_segv=0` keeps ASan from taking the fault jaic's own handler catches on purpose; the one test that stores through a wild address is skipped.
- Miri runs every library test of those crates by default, each in its own interpreter (nextest's `miri` profile in `.config/nextest.toml`), so a test that reaches something Miri cannot do fails alone and one that runs past three minutes is cut off and reported. `SKIP` in `run_miri.py` leaves out tests by name (a filter matches every test whose name contains it), each with its reason: Miri can't call foreign functions (most often the `dlopen` an interpreter that links native code makes at start-up, which every test that compiles a program reaches), install signal handlers, map guard pages, run inline assembly or switch stacks, and some tests are too slow to interpret. `run_miri.py --check` fails when an entry has no reason or no longer matches a test. `-Zmiri-disable-isolation` is on because sandbox tests read the clock and environment; `run_miri.py` adds `-Zmiri-permissive-provenance`, since program memory is reached through host addresses.

## Fixing reports and running locally

- A new test runs under Miri with nothing to add. One Miri cannot run gets a `SKIP` entry saying why; prefer moving its foreign calls behind a safe function so the logic stays covered.
- A sanitizer report is a bug: fix it and add a test that fails without the fix. Suppressions are a last resort and need a comment.
- Locally: `rustup toolchain install "$(python3 tools/ci/pins.py get rust_nightly)" --profile minimal --component miri --component rust-src`, then `python3 tools/ci/run_miri.py`. For ASan: `RUSTFLAGS=-Zsanitizer=address cargo +"$(python3 tools/ci/pins.py get rust_nightly)" test -Zbuild-std --target <host triple> -p jaic --lib` with its own `CARGO_TARGET_DIR`.

## Reproducing the Linux jobs on a Mac

[apple/container](https://github.com/apple/container) runs the jobs' x86-64 Ubuntu through Rosetta, so a Mac reproduces the address job. Start one long-lived container with the checkout and a cargo target on a large volume:

```sh
container run -d --name san --arch amd64 --memory 8g --cpus 6 \
  -v "$PWD":/src -v "$HOME"/san-target:/target -w /src ubuntu:24.04 sleep infinity
```

Inside it, install what the workflow's setup steps install: `tools/ci/install_ci_llvm_linux.sh` (LLVM, which needs `sudo`, `curl`, `gnupg` and `python3` first), rustup with `python3 tools/ci/install_pinned.py rust`, the `rust-src` component and `cargo-nextest`. Keep `CARGO_HOME` and `RUSTUP_HOME` under `/target` so a rebuilt container reuses them, and link `/src/target` to a per-sanitizer directory there. Then run the workflow's `env`, `RUSTFLAGS`, `CFLAGS_x86_64_unknown_linux_gnu`, jaifmt build and `cargo test` commands verbatim with `container exec`. Wrap each in `python3 tools/dev/build_slot.py run --`.

- A cold address run takes about two hours under Rosetta.
- A wild address that faults at a different address under the sanitizer, or a test that dies without a name, shows up the same way as on CI. Run the test binary alone with `ASAN_OPTIONS=handle_segv=1` for a stack of the fault.
- The thread job has not been run under Rosetta; treat a failure there as CI-only, or try an aarch64 container (drop `--arch amd64` and use `aarch64-unknown-linux-gnu`).

## Writing tests that survive a sanitizer

- A made-up address (`0xdead0000`) may be the sanitizer's shadow memory. A test of a wild pointer takes its address from `test_support::no_access::NoAccess`, address space reserved with no access.
- Handle values that tests expect to be unmapped lie above AddressSanitizer's low shadow (`0x7fff8000` to `0x8fff6fff`).
- The interpreter's memory probe uses the `read` and `write` system calls directly on Linux: the libc wrappers are intercepted, and a sanitizer checks the buffer in its shadow before the kernel can answer `EFAULT`.

## Environment and toolchain

`ASAN_OPTIONS` (`detect_leaks=0`, `handle_segv=0`), `TSAN_OPTIONS` (`halt_on_error=1`) and `MIRIFLAGS` are set in the workflow. The pinned nightly (`rust_nightly` in `.github/pins.json`) needs the `rust-src` and `miri` components.
