# Design review: stdlib, tools and build system

Reviewed at commit `b4ba02dff`. No code was changed.

## Summary

The top five, ranked by value against effort:

1. **Cut three import edges in the stdlib** (2.1). Importing `Hash_Map` reads 55,041 lines, because hashing pulls in files, processes and signals. Moving three small pieces of code takes it to 26,506 lines and 29% fewer compiler instructions. About ten other modules gain too.
2. **Get `main` green, then guard it with a short gate** (1.1). Only 49 of 1,547 push runs on `main` ever passed. Of the last 40 failed runs, only 5 had a single kind of job failing. Red jobs, not slow ones, decide the time from push to green.
3. **Let the native library cache reuse older entries** (2.2). One added line. The comment that forbids it describes a build script that has since changed.
4. **Decide once where a test file runs** (1.2). `jacket test` and `jailint` each work it out, and they disagree. I reproduced a lint warning that vanishes because of a neighbouring file.
5. **Give the engine one table of asset kinds** (1.3). Kinds are listed by hand in about 15 places. One kind was missed, so saving a scene drops an entity's animation clip without a word.

**Do the import edges first.** It is a small change, I tried it on a scratch copy, and it helps every program that uses those modules. Item 2 is worth more, but it is not one change: the jobs that are red today have to be fixed before a gate can keep them green.

Three likely bugs turned up on the way. They are listed in section 3 and are worth fixing whatever else you choose.

### How to read this

- **Measured** means I ran it. **Read** means I followed the code but did not run it. **Helper** means a subagent reported it and I did not check that detail again.
- Compiler work is counted in instructions (cachegrind, Linux x64, `jaic -check -serial_parse`, no `-cache`). Lines are what `jaic -deps` says was read.
- Line numbers marked `~` may be a few lines off.

---

## 1. Design changes

### 1.1 `main` is almost never green

**Now.** `ci.yml` runs on each push to `main` (`.github/workflows/ci.yml:1-5`). A started run finishes, and only the newest waiting push is kept (the `concurrency` block). Push runs so far, from the GitHub API:

| Result | Runs |
|---|---|
| Passed | 49 |
| Failed | 183 |
| Cancelled, mostly replaced by a newer push | 1,313 |
| All | 1,547 |

The last pass was `eb1cd814` on 2026-12-20. The two before it were on 19 and 14 December. I listed the failed jobs in the last 40 failed runs, 16 to 21 December. Matrix legs count as one kind of job:

| Job | Runs it failed in, of 40 |
|---|---|
| stdlib runtime tests | 38 |
| compiler | 35 |
| third-party projects | 24 |
| jaic on Windows x64 | 24 |
| shellcheck | 23 |
| scripting interpreter | 21 |
| Linux clipboard | 19 |
| replay fuzz regressions, TPDE | 17 each |
| docs and tooling checks | 15 |

In 27 of the 40 runs, between 5 and 13 kinds of job failed. Only 5 runs had one kind failing.

**How it got that way.** Pushes go straight to `main` from several sessions at once, and nothing has to pass first. A new failure lands among old ones, so nobody can tell whose it is.

**Harm.** You measure CI by push to all green, and most pushes never get there. A red run also stops being a signal. Several of the failing checks are cheap and give the same answer every time: shellcheck, Python text encoding, policy tests, the generated-sources check, `Jai lint`.

**Better.**
1. Fix the persistently red jobs, starting with the cheap ones.
2. Have sessions push to a branch such as `next`. A short job there runs only the cheap checks that always give the same answer, and moves `main` forward when they pass.
3. Leave the long tests on `main`. When one goes red there, fixing it comes before new work.

**Deleted.** Nothing at first. Once `main` stays green, much of the machinery for skipping jobs can go (1.7).

**Size and risk.** The gate is one small workflow and a change of habit. The red jobs are the real work, and I did not find the cause of each. Each step stands alone.

**Sure?** High on the counts. Medium on the gate: it would not have stopped the stdlib runtime failures, which are the most common. If most red jobs turn out to be runner trouble rather than real failures, the fix is retries and pinned packages instead.

### 1.2 Two tools decide where a test file runs, and they disagree

**Now.** A test file can say `only(.LINUX)`, `skip_on(...)` and so on. `jacket test` reads that in `crates/jacket/src/test/discover.rs:197,282,332-348`. `jailint` reads it again in `crates/jailint/src/driver/plan.rs:33-96`. There is a third piece in `jaic::test_notes::test_program_root`.

`jailint`'s `unit_group` (`plan.rs:64`) leaves out only files that run *nowhere*. If the first file in a folder is Linux-only, the whole folder is checked as one program under that file's rules.

**Harm, measured.** I made a folder with one file, `queries.jai`, holding an unused variable inside `#if OS == .WINDOWS`. With `-os windows`, `jailint` reports it. I then added a sibling `basics.jai` marked `only(.LINUX)`. `jailint` now reports nothing. `stdlib/System/tests` has this same shape. The lint legs for other systems exist to catch exactly this.

**How it got that way.** The rules grew one fix at a time: `6ca579923`, `eb4d127c0`, `0fe34d2cb`, `6ec47f29c`, `8227a37a2`.

**Better.** One function in `jaic::test_notes` takes a file and a target, and returns whether it runs, with the reason if not. Both tools call it, and both group files by the answer.

**Deleted.** The second classification in `plan.rs` and most of the one in `discover.rs`.

**Size and risk.** Small to medium. Steps: add the shared function with tests; move `jacket test`; move `jailint`; fix the warnings that then appear.

**Sure?** High, since I reproduced it. Listing tests for another OS is already underway and should use this same function.

### 1.3 The engine lists its asset kinds by hand in about 15 places

**Now.** `Handle_Kind` (`examples/engine/modules/Engine/scene_io.jai:344`) knows four kinds: mesh, texture, material and audio clip. The editor has its own `Asset_Kind` (`editor/pane_assets.jai:7`). More switches are in `fields.jai:115`, `widgets.jai:~745-768`, `thumbnails.jai:33`, `scene_io.jai:643,1115` and seven places in `assets_model.jai`.

**Harm.** `is_savable` (`scene_io.jai:362`) returns false for any other `Handle(...)`, with no message. `Property_Animator.clip` is a `Property_Clip_Handle` (`animation/property.jai:248`), which is a fifth kind. So the clip is dropped on save, on copy and paste, when a delete is undone, and when Play stops (`editor/play.jai:34`). I read this path but did not run it.

**Better.** One `register_asset_type` call per kind gives its name, file extensions, load, release, icon and thumbnail. Saving, the inspector and the asset pane all read that table. A handle whose type is not registered is an error when the component is registered.

**Deleted.** About 150 to 200 lines of switches (estimate).

**Size and risk.** Medium. Steps: make the unregistered case an error, which exposes the bug; add the table; move one switch at a time. Clips made in the timeline live only in memory, so reopening a scene also needs a clip file format.

**Sure?** High that the clip is not written. A quick save and reload would settle it.

### 1.4 Opening a WebGPU window is written eight times

**Now.** Device, surface, resize and present code is in:
- `webgpu-triangle/main.jai:58,160,223`
- `webgpu-raymarch:29,118,170`
- `textured-cube:62,149,390`
- `raymarch_gpu.jai:65,186,261`
- `game3d/game/render.jai:89,149,273`
- the engine: `platform.jai:285-387` and `render/gpu.jai:59`
- the UI module, twice: `UI/render.jai:225-315`, and `UI/app.jai:197-265` with `UI/gpu.jai:70`

A recent fix (`037babe9b`) added `Frame_Queue` and `webgpu_surface_step` to `Extensions/WebGPU` (`module.jai:143-240`). Only the engine calls `webgpu_surface_step`.

**Harm.** A fix reaches one copy. Hidden windows are handled four ways, and `webgpu-raymarch` spins (helper). In `UI/render.jai`, `present` resizes straight after a failure without releasing the frame's texture.

**Better.** `Extensions/WebGPU` gets `Gpu`, `Gpu_Surface`, `begin_frame` and `end_frame`. `begin_frame` returns nothing to draw into when the window is hidden, so the caller cannot get it wrong.

**Deleted.** About 500 lines from examples and UI. Another 400 to 500 move out of the engine (helper's estimate).

**Size and risk.** Medium. Move the triangle example first, then the others, then UI, then the engine. The risk is the differences between Metal, Vulkan and the browser, so each step needs a run on each.

**Sure?** High on the duplication. Medium on one design fitting all eight.

### 1.5 The move to `Extensions/File` and `Extensions/Text` stopped halfway

**Now.** `docs/extensions/organization.md` says code that uses `Extensions/File` or `Text` does not also import the public `File` or `String`. Without tests, 27 Extensions modules still import `String`, 14 import `File`, 10 `Hash_Table` and 3 `File_Utilities`. Fourteen import both `String` and `Text`.

The naming rules drifted the same way. `docs/maintainers/stdlib/api-guidelines.md` forbids names like `free_thing` and `thing_free`. Public names include `gltf_free`, `tls_config_free`, `json_reader_free`, `ring_deinit`, `udp_close`, `free_grid` and `free_package`. The guide disagrees with itself: its Ownership section asks for `free_json`, and its Naming section forbids it.

**How it got that way.** A module that defines `free` hides Basic's `free(*void)`. Authors avoided that with longer names. The rule was written later, and nothing checks it.

**Harm.**
- Two string and two file libraries inside one module.
- UTF-8 encoding is written by hand in seven places, although `Text.encode` exists (`Text/utf8.jai:94`).
- `edit_distance` is written three times, with different limits.
- Callers must remember a different release name for each module.
- `Udp` is its own module with its own conventions (`udp_open` returns a bool, IPv4 only) for one user, `engine/modules/Net/transport_udp.jai:37`. It belongs in `Io`.

**Better.** Settle the release rule first: `free` releases memory, `close` shuts down something live, with no per-type names. Solve the hidden `free` once, for example by having modules import Basic's under a name. Then finish the move one module at a time. Add a lint that bans the replaced modules inside `Extensions`, on by default, with a written reason to opt out.

**Deleted.** The hand-written UTF-8, two copies of `edit_distance`, the `Udp` module, and `tools/ci/check_format_free.py`, which checks only modules that already follow the odd name.

**Size and risk.** Large in total, small per module. The risk is churn in examples. Turn on the lint first, with today's offenders listed as exceptions, so the list can only shrink.

**Sure?** High on the facts. Medium on the order: if you like the per-type names, change the guide instead.

### 1.6 Compiler test cases come in five formats

**Now.** Cases live in:
- `tests/compiler/regressions` (494 top-level files)
- `tests/spec` (415 files)
- `tests/corpus` (321 files, with a 4,568-line `manifest.json` that holds a hash per file)
- `tests/compiler/language/manifest.json` (29 cases)
- `examples.json`

They are read by `stdlib_runtime.py` (680 lines), `stdlib_test_catalog.py` (248), `jaic_sweep.py` (1,057), `windows_cross.py` (882) and four smaller readers. `jacket test` already has a match for the common directives: `compile_fail`, `skip_on`, `only`, `interp_only`, `warns`, `exit`, `should_fail` and expected output (`docs/tools/jacket-test.md:80-166`).

**Harm.** Every rule about where a test runs exists twice, once in Python and once in Rust. Some checks can no longer do anything:
- `USER_DEFERRED_CAPABILITIES` is an empty table (`tools/stdlib/case_capabilities.py:7`). The 68 `required_capabilities` directives now only build a skip message.
- `fixture_stale_contract_reason` in `windows_cross.py` compares a file with a hash it no longer has, so it always returns nothing.

**Better.** One case format, the one `jacket test` uses, and one runner.

**Deleted.** Most of the four Python runners and the manifest, more than 2,000 lines of Python (estimate).

**Size and risk.** Large. Start with the rejection cases (`check-fail`), which need no running program. Compare the case count before and after each step.

**Sure?** Medium. The counter-argument is real: testing the compiler through a larger tool means a bug in that tool hides compiler bugs. Running Windows programs from Linux also needs a home. If those two weigh more, delete the dead checks and stop there.

### 1.7 CI lists that people keep by hand

**Now.** A helper sorted 79 fixes to `ci.yml`. 25 added a missing package or tool, 24 corrected a hand-written test or path name, and 12 fixed job skipping.

- **Skipping jobs by path** takes about 2,860 lines with its tests (`job_inputs.py`, `ci_changes.py`, `select_tests.py`). It skipped no path-gated job in the 24 runs that finished since the last pass (helper), because each run covers everything since that pass.
- **Narrowing by branch** (`ci_changes.py:522-536`) cannot be reached by a push to `main`, and only 4 of 1,733 runs were pull requests.
- **Tests on other CPUs** are lists to opt in: `tools/dev/{i686,s390x,armv7,powerpc64}-roots.txt` name 87, 69, 15 and 93 of 177 roots. The s390x list misses 27 roots that powerpc64 runs, although both are big-endian.

**Better.** Turn the four lists into exceptions with a reason each. Run every job unless the change touches only a short list of leaf folders, such as docs. Install packages from one list per job type.

**Deleted.** Up to 2,000 lines of Python (estimate).

**Size and risk.** Medium. Do the CPU lists first. Do the skipping last, after 1.1: once `main` is green often, skipping may start to pay off. That would prove me wrong.

**Sure?** High on the CPU lists, medium on the skipping.

### 1.8 `jacket` builds compiler commands by hand

**Now** (helper). Eight places put `jaic` flags together as raw words: `test/golden.rs:256,287,375,876`, `shared.rs:309`, `doctest.rs:870`, `build.rs:419,471`, `deps.rs:73`. `doc/mod.rs:161` forgets `-I`. There are two designs for `--target`, `target.rs` and `target_words.rs`, and `without_target` exists three times.

**Better.** One typed command builder that owns every flag, and one target type.

**Deleted.** About 270 lines. **Size and risk.** Small, one caller at a time. **Sure?** Medium, since I did not re-check each line.

---

## 2. Faster and lighter

### 2.1 Three import edges make small modules expensive

**Now.** `Hash_Map` needs two hash functions from `Digest` (`Hash_Map/module.jai:481-490`). `Digest` imports `Extensions/File` for one procedure. `File` imports `System` to read environment variables. `System` imports `Process`, which brings in the POSIX process and signal bindings.

| Import | Lines now | After | Instructions now | After |
|---|---|---|---|---|
| `Basic` alone | 20,151 | 20,151 | 129M | 130M |
| `Hash_Map` | 55,041 | 26,506 | 235M | 167M |
| `Digest` | 54,319 | 25,784 | 234M | 167M |
| `Deflate` | 56,556 | 28,021 | 236M | 169M |
| `Csv` | 59,921 | 32,975 | 241M | 176M |
| `Image` | 62,375 | 35,429 | 243M | 178M |
| `Uuid` | 66,358 | 39,524 | 250M | 185M |
| `Spatial` | 64,205 | 41,723 | 253M | 194M |
| `Http` | 114,892 | 103,428 | 332M | 311M |
| `UI` | 173,281 | 173,277 | 653M | – |

Measured by changing a scratch copy of the stdlib and checking an empty program with one import. `UI` and `Font` do not gain, because they reach the same modules by other routes.

**Better.**
1. Move `digest_file` (`Digest/api.jai:169`) into `Extensions/File`. It has one other caller, `Postgres/managed.jai:275`. This edge alone gives nearly all of `Hash_Map`'s gain.
2. Put the environment read in a small internal module, for `File/temp.jai:12`, `File/places.jai:9-40` and `File/operations.jai:610`. `File` then drops from about 52,000 to 37,000 lines.
3. Move the JSON glue in `Io/json.jai` and `Time/interop.jai:76-164` to a place you opt into. Every `Io` and `Time` user reads `Json` today.
4. Add a check that records lines read per module and fails when one grows past its limit. Without it the edges come back.

**Cost.** `digest_file` and `read_json` change module. That is allowed in `Extensions`.

**Size and risk.** Small. Each edge is its own commit. **Sure?** High. The incremental cache hides part of this on repeat builds, so the gain is largest on cold builds, in CI and in the editor's first check.

**Related: program size.** Importing a module without using it also costs bytes. An optimized program that prints "hi" is 247,064 bytes with `Basic`, 370,904 with `Io` and 595,776 with `UI`, which also links libX11. For UI the likely cause is the state it adds to the context (`UI/tree.jai:304`). I did not find the cause for `Io`.

### 2.2 The native library cache starts from nothing on any change

**Now.** `.github/actions/native-libs-cache/action.yml:22-27` has no `restore-keys`. Its comment says the build script "only looks for missing libraries", so old ones would be reused wrongly. That stopped being true in `b3c931c3d`: `missing` (`tools/native_libs/build_native_libs.py:274`) now compares a key for each library (`library_key`, line 186).

**Harm.** One changed source discards every library. Runs that missed the cache built 633 to 724 libraries across their jobs, against 159 otherwise (helper). The cache is saved only when a job succeeds, and on a red `main` that is rare, so misses repeat.

**Better.** Add `restore-keys` with the same prefix. The helper-library entry in the same file already works this way. Then replace the long list of hashed paths with the per-library keys.

**Deleted.** The stale comment; later the path list and `test_native_libs_cache_key.py`.

**Size and risk.** One line. `library_key` does not cover the scripts the builder imports, such as `tools/toolkit/`, so add those first. **Sure?** High on the logic, medium on how much sooner a run ends, because the longest jobs wait on tests too.

### 2.3 The text buffer cannot say what changed

**Now.** `find_text` (`Text_Buffer/module.jai:~410`) copies the whole buffer for each match. The editor calls it once per match, up to `MAX_MATCHES` = 5,000 (`examples/editor/editor.jai:929-971`).

Each keystroke copies the text again for the language server and again for highlighting (`language.jai:17`, `semantic.jai:230`), then compares the copies to learn whether anything changed.

**Harm.** Measured: 200,008 temporary bytes per match in a 200,001-byte buffer. By arithmetic, 5,000 matches is about 1 GB of temporary memory for one typed letter. A keystroke in the same file copies about 800 KB and compares about 400 KB (helper's count). `editor_text_width` (`UI/text_edit.jai:1505`) also walks every line of the file to find the widest.

**Better.** The buffer searches across its pieces without copying. It keeps a version number and a short list of edits, and answers `changes_since(version)`. The language server, highlighting and search marks all use that.

**Deleted.** About 125 lines in the editor, mostly copy and compare (helper's estimate).

**Size and risk.** Medium. Steps: search in place, which is the largest win and stands alone; add line starts in one batch when pasting; then the edit list. **Memory.** One small record per edit, dropped once every reader has seen it. **Sure?** High on search. The rest is worth it as much for simpler code as for speed.

### 2.4 Every JSON value is 104 bytes, and every number is an allocation

**Now.** `Json_Value` (`Json/value.jai:40`) holds a string, an array of items and an array of members side by side, though it only ever uses one. Numbers are kept as separately allocated text.

**Harm, measured.** `[1,2,...,10]` is 22 bytes of input. It takes 13 allocations and 3,547 bytes requested. A 98-byte completion reply takes 21 allocations. By arithmetic, a reply with 5,000 semantic tokens has 25,000 numbers, so 2.6 MB of values and 25,000 small allocations.

**Better.** Keep one of the three at a time, for about 24 to 32 bytes a value. Let the document own one block of memory, so freeing it is one call.

**Cost.** Changing a parsed value needs the document's allocator, so `push` and `set` change. Users to move: `Gltf`, the UI theme and dock files, `Postgres`, the editor and the engine's scenes.

**Size and risk.** Medium to large. Add the shared memory block first, because it does not change the layout. **Sure?** High on the numbers. Turning on the existing `borrow` option in the editor may give much of the gain for little work, so try that first.

### 2.5 One CI step repeats a check that already ran

**Now.** `ci.yml:643-648` runs `jailint -A all -D platform_leak` on the stdlib. The normal lint already covers it: `jacket.toml:52` turns the rule on, and `JAI_LINT_DIRS` (`tools/dev/dev.py:51`) includes `stdlib`.

**Harm.** `leak.rs:51-134` compiles once for each module and system, starting fresh each time, about 800 compiles. The step also does about 1,500 checks whose results are thrown away (helper's counts).

**Better.** Delete the step. Later, check each system with one generated program that imports every module. The trap there is that some errors stop the whole compile and hide the rest.

**Size and risk.** Tiny for the deletion. The normal lint runs with `-D warnings` (`dev.py:399`), so a leak fails it too. Plant one leak to confirm before deleting. **Sure?** High that it repeats, from reading.

### 2.6 The UI renderer sends and allocates more than it needs

**Now, from reading.**
- `Instance_Data` (`UI/render.jai:64`) is 96 bytes for every glyph. A glyph needs about 32. For 10,000 glyphs that is 960 KB per frame instead of about 320 KB.
- `render.jai:769-771` and `draw.jai:89-90` call `array_reset`, which frees the memory, so each frame allocates it again. `array_reset_keeping_memory` exists and is used at `draw.jai:281`.
- One new glyph uploads the whole 1024×1024 atlas, 1 MB (`render.jai:~859-869`).
- `Node` is 1,160 bytes (`tree.jai:91`). Every label carries the fields for splitters, scrolling, dragging and popups.

**Better.** Fix the resets now. Upload only the changed rows of the atlas. Give glyphs their own small instance type. Move the rare node fields to a side table.

**Size and risk.** The first two are tiny. The glyph type is small, but touches the shader and drawing order. The node split is medium, and I would do it last. **Sure?** High on the sizes. I did not measure what share of a frame they take.

### 2.7 The engine repeats work that grows with the scene

**Now, from reading; the arithmetic is a helper's.**
- **Hierarchy.** An entity knows only its parent. `children_of` (`hierarchy.jai:45`) scans every entity that has one. With 5,000 entities the hierarchy pane makes up to 20 million comparisons per click.
- **Sorting.** `update_world_matrices` (`hierarchy.jai:73`) rebuilds a list each frame and sorts it by insertion. In a bad order, 1,000 copies of a small prefab cost about 1.5 million moves per frame. `sort_blended` (`render/scene.jai:704`) does the same.
- **Meshes.** Changing one mesh repacks and uploads all of them (`render/scene.jai:177-233`). With 200 meshes of 5,000 vertices that is 48 MB instead of 240 KB.

**Better.** Build one table of children per pass. Sort by depth with counting. Place meshes with the `Offset_Allocator` the stdlib already has. Show only visible rows, since `tree_view` exists.

**Size and risk.** Small each, except meshes, which is medium. **Memory.** One index per entity. **Sure?** High on the shape of the code. The numbers depend on the scene, and small scenes will not notice.

### 2.8 Smaller speed ideas for the tools

- `jacket test --check-only` compiles each test root twice, 104 compiles instead of 52 on a cold run (`stages.rs:486-492`; helper). This was fixed, reverted (`40c5cba52`) and partly hidden by a cache (`7c0f2b66c`). Read the revert first.
- `jailint` checks the bodies of shared modules again for each root, so Basic's are checked about 1,500 times (`lint_root.rs:87,129`; helper, medium confidence).
- Stdlib tests on Linux wait for the macOS compiler build too, because `needs` covers the whole matrix (`ci.yml:1085`). One reusable workflow per platform fixes that, and removes the 67-line script Windows uses to wait.
- The coverage job runs most of the suites a second time (`ci.yml:~1231`). It was the last job to finish in 12 of 50 runs (helper). Collect coverage in the first run if its results stay the same.

---

## 3. Likely bugs found on the way

I ran the second. The other two come from reading.

1. **Scenes lose their animation clip** on save, paste and Play then Stop. See 1.3.
2. **Freeing a shared text view empties the owner's text.** `free` (`UI/text_edit.jai:127`) always calls `free_buffer(text_buffer(edit))`. For a view made with `share_text`, that is the owner's buffer. I freed a view of "hello world", and the owner's text was then empty. The comment on `share_text` (line 165) tells callers to free views first, which is exactly what triggers it. The editor uses `share_text` at `editor.jai:350`.
3. **A typo in the editor's settings can wipe them.** `load_config` (`editor/config.jai:37`) returns defaults when the file does not parse. `editor.jai:261` saves those over the file when the editor closes.

## 4. Small clear wins

- Delete `USER_DEFERRED_CAPABILITIES` and `fixture_stale_contract_reason` (1.6).
- `System` exports `output_directory`, `output_path` and `resolve_output_directory`, which exist for this repository's own tools (`System/module.jai:88-118`). Move them to an internal module.
- `stdlib/Extensions/README.md` misses 17 modules, and `docs/extensions/organization.md` misses 12 and names some that are gone. Generate the first and cut the list from the second.
- `JACKET_GPU` is read in `example_tests.sh:8,25` and set nowhere. `--strict` does nothing in `stdlib_runtime.py` (helper).
- `jacket test` falls back to the host without saying so (`test/mod.rs:175-188`; helper). It should be an error with a hint.
- Lint limits are copied through four layers of settings (`schema.rs:291` to `syntax.rs:18`; helper).
- `engine/editor/style.jai:4-13` puts sRGB values in a linear `Color` (helper).
- Ask whether anyone still runs `tools/audit/compiler_surface.py` (1,653 lines). No workflow does (helper).

## 5. Looked at and left alone

- **HTTP server and client.** Well tuned. No finding.
- **Shared derive code.** `Json` and `Toml` share a core. The others differ for good reasons.
- **The many tiny modules in `stdlib/internal`.** Slightly untidy, no real harm.
- **Sharing one compiler build between CI jobs.** 37 jobs build it, but that is only about 8% of runner time (helper).
- **Merging 2D and 3D physics.** They look alike, but one shared version would be harder to read.
- **Environment settings, formatter settings, downloads and lock files in `jacket`.** Sound as they are.

## 6. Work already underway elsewhere

I found no reason to object to any of it. Two notes:

- Listing tests for another OS should build on one shared classification (1.2), or it will become a third copy.
- Generated bindings make 2.1 more useful. Smaller binding parts help only if small modules stop importing the large ones.

## 7. Not covered

- **CI:** `release.yml` and the fuzz and sanitizer workflows.
- **Tools:** the bindings generator, `fetch_upstreams`, and the insides of coverage and benchmarks.
- **Stdlib:** the insides of `Postgres`, `Protobuf`, `Grpc` and `Audio`, and how `Font` caches shaped text.
- **Examples:** the engine's networking, navigation and particles. The music, trace viewer, image viewer and chat programs were only searched.
- **Docs:** their structure and lists only, not the text or the site's assets.
- **Platforms:** all measurements are from Linux x64. Nothing was run on a GPU, macOS or Windows.
