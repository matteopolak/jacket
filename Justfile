# Developer commands. `just --list` shows them; docs/tools/development.md explains them.
# The logic lives in tools/dev/dev.py and tools/dev/*.sh; CI runs these recipes too, so a local run and
# CI cannot drift apart. Needs just >= 1.58 (recipe options).

set shell := ["sh", "-cu"]
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

py := if os() == "windows" { "python" } else { "python3" }

# The Python scripts import their cross-folder helpers as `from toolkit.repo import ROOT`; every recipe sees tools/ on the module path.
export PYTHONPATH := justfile_directory() / "tools"

# Parallel cargo jobs. 3 suits a 16 GiB machine; JAI_JOBS or --jobs overrides it.
default_jobs := env("JAI_JOBS", "3")

[private]
default:
    @{{ just_executable() }} --list --unsorted

# Build jaic, jailsp, jailint and target/jaifmt, plus the native libraries and helpers a release ships (--native=false skips them).
[group('build')]
[arg("release", long, value="true")]
[arg("native", long)]
[arg("jobs", long, short="j")]
build release="false" native="true" jobs=default_jobs:
    {{ py }} tools/dev/dev.py build -j {{ jobs }} {{ if release == "true" { "--release" } else { "" } }} {{ if native == "false" { "--no-native" } else { "" } }}

# Format Jai (jaifmt) and Rust (rustfmt, item spacing); paths narrow it to files or directories.
[group('check')]
[arg("check", long, value="true")]
[arg("staged", long, value="true")]
[arg("lang", long, pattern="jai|rust|all")]
[arg("jobs", long, short="j")]
fmt check="false" staged="false" lang="all" jobs=default_jobs *paths:
    {{ py }} tools/dev/dev.py fmt -j {{ jobs }} --lang {{ lang }} {{ if check == "true" { "--check" } else { "" } }} {{ if staged == "true" { "--staged" } else { "" } }} {{ paths }}

# Lint Jai (jailint -D warnings) and Rust (clippy -D warnings); --fix applies the safe fixes.
[group('check')]
[arg("fix", long, value="true")]
[arg("staged", long, value="true")]
[arg("release", long, value="true")]
[arg("lang", long, pattern="jai|rust|all")]
[arg("os", long, pattern="|linux|windows|macos|wasm")]
[arg("jobs", long, short="j")]
lint fix="false" staged="false" release="false" lang="all" os="" jobs=default_jobs *paths:
    {{ py }} tools/dev/dev.py lint -j {{ jobs }} --lang {{ lang }} {{ if os != "" { "--os " + os } else { "" } }} {{ if release == "true" { "--release" } else { "" } }} {{ if fix == "true" { "--fix" } else { "" } }} {{ if staged == "true" { "--staged" } else { "" } }} {{ paths }}

# Check that the VS Code extension's generated grammar and schemas are current (skipped without node 24).
[group('check')]
editor:
    {{ py }} tools/dev/dev.py editor

# Lint, type-check and format-check the documentation site's JS and CSS (needs pnpm); --fix formats them.
[group('check')]
[arg("fix", long, value="true")]
site-assets fix="":
    {{ py }} tools/dev/dev.py site-assets {{ if fix == "true" { "--fix" } else { "" } }}

# Lint, type-check and format-check the TypeScript scripts under tools/ (needs pnpm); --fix formats them.
[group('check')]
[arg("fix", long, value="true")]
tools-scripts fix="":
    {{ py }} tools/dev/dev.py tools-scripts {{ if fix == "true" { "--fix" } else { "" } }}

# Run the Neovim plugin's headless tests (editors/nvim); builds a debug jailsp for the end-to-end ones. Fails without nvim 0.11.
[group('test')]
[arg("unit", long, value="true")]
[arg("jobs", long, short="j")]
nvim-test unit="false" jobs=default_jobs:
    {{ py }} tools/dev/dev.py nvim -j {{ jobs }} {{ if unit == "true" { "--unit" } else { "" } }}

# Run the Emacs package's ERT tests (editors/emacs); builds a debug jailsp for the Eglot ones. Fails without Emacs 29.
[group('test')]
[arg("unit", long, value="true")]
[arg("jobs", long, short="j")]
emacs-test unit="false" jobs=default_jobs:
    {{ py }} tools/dev/dev.py emacs -j {{ jobs }} {{ if unit == "true" { "--unit" } else { "" } }}

# What CI's format and lint steps run: fmt --check, then lint, over everything, plus the editor checks.
[group('check')]
[arg("jobs", long, short="j")]
check jobs=default_jobs:
    {{ just_executable() }} fmt --check --jobs {{ jobs }}
    {{ just_executable() }} lint --jobs {{ jobs }}
    {{ just_executable() }} editor
    {{ just_executable() }} nvim-test --unit

# Run the cargo tests (a crate and a test-name filter narrow them) and the tools/ unittests.
[group('test')]
[arg("suite", long, pattern="cargo|tools|all")]
[arg("crate", long)]
[arg("jobs", long, short="j")]
test suite="all" crate="" jobs=default_jobs *filter:
    {{ py }} tools/dev/dev.py test -j {{ jobs }} --suite {{ suite }} {{ if crate != "" { "-p " + crate } else { "" } }} {{ filter }}

# Turn on the hooks in .githooks for this clone and its worktrees (a relative core.hooksPath).
[group('setup')]
hooks:
    {{ py }} tools/dev/dev.py hooks

# The text checks CI runs on every push: style (file length, banners), paths (repo paths named in docs), ci-sources (include_str! inputs), guide-files (guide code blocks against docs/examples), stdlib-docs (undocumented public stdlib declarations; builds jaic), stdlib-sources (unknown `Sources:` keys, and how many declarations have none; builds jaic). Names narrow them.
[group('check')]
repo-checks *names:
    {{ py }} tools/dev/dev.py repo-checks {{ names }}

# Set the compiler version in Cargo.toml, both lock files and the CHANGELOG header, then regenerate the jaifmt and Neovim version files (tools/bump_version.py).
[group('setup')]
bump-version version:
    {{ py }} tools/bump_version.py {{ version }}

# Download the pinned upstream Jai projects into corpus/upstream (inert test input).
[group('setup')]
fetch-upstreams *args:
    {{ py }} tools/fetch_upstreams.py {{ args }}

# Build the browser compiler bundle (wasm32) into target/wasm.
[group('web')]
wasm *args:
    {{ py }} tools/browser/build_scripting_wasm.py --release --output target/wasm {{ args }}

# Build the stdlib docs site into target/doc-site; --wasm adds the browser compiler so Run buttons work, --serve then serves it on --port.
[group('web')]
[arg("wasm", long, value="true")]
[arg("serve", long, value="true")]
[arg("port", long)]
[arg("jobs", long, short="j")]
docs wasm="false" serve="false" port="8000" jobs=default_jobs:
    {{ py }} tools/dev/dev.py docs -j {{ jobs }} --port {{ port }} {{ if wasm == "true" { "--wasm" } else { "" } }} {{ if serve == "true" { "--serve" } else { "" } }}

# Build and run one program from examples/ with the release jaic, passing ARGS (after `--`) to it; with no name, list them.
[group('web')]
[arg("jobs", long, short="j")]
run-example jobs=default_jobs name="" *args:
    @{{ py }} tools/dev/dev.py run-example -j {{ jobs }} {{ name }} {{ args }}

# Summarize a `samply record --save-only --unstable-presymbolicate` profile (docs/tools/benchmarks.md#profiling): hot functions by self and inclusive samples.
[group('test')]
profile-report profile *args:
    {{ py }} tools/profile_report.py {{ profile }} {{ args }}

# Open VS Code with only the freshly built extension, on FOLDER or a temporary copy of examples/.
[group('web')]
[arg("debug", long, value="true")]
[arg("jobs", long, short="j")]
vscode-try debug="false" jobs=default_jobs folder="":
    {{ py }} tools/dev/dev.py vscode-try -j {{ jobs }} {{ if debug == "true" { "--debug" } else { "" } }} {{ folder }}

# Run an editors/vscode package script (lint, test, build, package, ...) through pnpm.
[group('web')]
[working-directory('editors/vscode')]
vscode script="lint":
    pnpm install --frozen-lockfile --ignore-scripts
    pnpm run {{ script }}

# Scripted editing session against examples/editor, headless plus one GPU frame (local only, needs native libs).
[group('test')]
ui-editor-smoke *args:
    jaic examples/editor/smoke.jai -interp {{ args }}

# Local smoke test of examples/game3d: the job system, meshoptimizer, the intro clip and offscreen WebGPU frames (needs a GPU adapter, no window). Not run by CI; docs/tools/dogfood.md.
[group('test')]
dogfood-3d:
    sh examples/game3d/tools/smoke_game.sh

# Local smoke tests of the dogfood apps in examples/game2d, examples/kvdb, examples/sitegen and examples/seek: the backend with a throwaway PostgreSQL, a load test over HTTP and HTTPS, and the game's scripted session. Not run by CI; docs/tools/dogfood.md.
[group('test')]
dogfood:
    WITH_GAME=1 sh examples/game2d/tools/smoke_server.sh
    sh examples/kvdb/tools/smoke.sh
    sh examples/sitegen/tools/smoke.sh
    sh examples/seek/tools/smoke.sh
    sh examples/editor/tools/smoke.sh
    sh examples/chat/tools/smoke.sh
    sh examples/chip8/tools/smoke.sh
    sh examples/imageview/tools/smoke.sh
    sh examples/music/tools/smoke.sh
    sh examples/term/tools/smoke.sh
    sh examples/traceview/tools/smoke.sh

# Local wall-clock gate; shared runners are too noisy for automatic CI enforcement.
[group('test')]
lsp-latency server formatter output *args:
    {{ py }} tools/bench/request_latency.py --server "{{ server }}" --formatter "{{ formatter }}" --output "{{ output }}" --limits tools/bench/request-latency-limits.json --max-load 4 {{ args }} examples/basics/structs.jai examples/kvdb/main.jai examples/editor/editor.jai

# Lock FOLDER so only the binaries in its bin/ folder (--bin) can read it: `setup FOLDER`, `unlock FOLDER`, or `status`. Calls sudo (on Windows, run it from an elevated prompt). docs/tools/lockdown.md.
[group('lockdown')]
[arg("action", pattern="setup|unlock|status")]
[arg("bin", long)]
[arg("account", long)]
[arg("move", long, value="true")]
lockdown action folder="" bin="" account="" move="false":
    {{ py }} tools/lockdown/workflow.py {{ action }} {{ if folder != "" { quote(folder) } else { "" } }} {{ if bin != "" { "--bin " + quote(bin) } else { "" } }} {{ if account != "" { "--account " + account } else { "" } }} {{ if move == "true" { "--move" } else { "" } }}

# Build FILE with the locked compiler and run it, both sandboxed, passing ARGS (after `--`) to the program; FILE's folder is readable, --read adds comma-separated paths.
[group('lockdown')]
[arg("read", long)]
locked read="" file *args:
    {{ py }} tools/lockdown/workflow.py run {{ quote(file) }} {{ if read != "" { "--read " + quote(read) } else { "" } }} -- {{ args }}

# Compare the locked compiler (A) with a fresh release jaic (B) on SETs (files, folders, grid, gen:SEED:COUNT), sandboxed, with tests/compiler/divergences/expected.json when present; one file shows both outputs side by side.
[group('lockdown')]
[arg("mode", long, pattern="check|interp|run|run-opt")]
[arg("b", long)]
[arg("out", long)]
[arg("jobs", long, short="j")]
compare mode="run" b="" out="" jobs=default_jobs +sets:
    {{ py }} tools/lockdown/workflow.py compare --mode {{ mode }} --jobs {{ jobs }} {{ if b != "" { "--b " + quote(b) } else { "" } }} {{ if out != "" { "--out " + quote(out) } else { "" } }} {{ sets }}
