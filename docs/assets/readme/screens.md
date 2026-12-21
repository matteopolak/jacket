# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README. The images are made from
real runs, not drawn: the coloured output is kept in `screens.console.json`, `crates/jacket/src/doc/console_svg.rs` writes the SVGs, and
the files are listed under `console-files` in the root `jacket.toml`, so `jacket doc --check` (run by CI) fails when a command's output
or an image is out of date. To regenerate, run `jacket doc --accept`; it also rewrites every guide's console blocks whose output
changed, so review the diff and keep only the files under `docs/assets/readme/`. The blocks are `cache` blocks: delete
`screens.console.json` to run them again. The code samples in the README (`users.jai`, `greeting.jai`) are copies of
`docs/examples/readme/users/users.jai` and `docs/examples/readme/hello/tests/greeting.jai`; change both together.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
❯ users  aarch64-apple-darwin · jaic 0.47.0
  front end                 33 ms   50%
  compile-time code        1.1 ms    2%
  prepare output           2.5 ms    4%
  codegen                   12 ms   18%  cranelift 0.134.4 · 10 threads
  link                      18 ms   27%  ld 27106.1 (Apple)
  output                 target/out/host/debug/users
✓ built debug [unoptimized] in 0.07 s
  running    target/out/host/debug/users
Ada writes ["Jai", "C"]
{"name":"Grace","languages":[]}
```

```console cwd=../../examples/readme/new svg=new cache
$ jacket new hello
❯ hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
✓ created hello
```

```console cwd=../../examples/readme/hello svg=run cache
$ jacket run
❯ hello  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 17 ms   22%  build script
    compile                7.8 ms   10%
    run                    9.2 ms   12%
  hello                     59 ms   78%
    parse                  0.8 ms    1%
    type check              35 ms   46%
    codegen                5.0 ms    7%  cranelift 0.134.4 · 10 threads
    link                    19 ms   24%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.05 s
  running    target/out/host/debug/hello
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
❯ hello  test · 1 test · 1 threads
  ✓ greets_by_name               61 ms
✓ 1 passed in 0.06 s
```
