# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
❯ users  aarch64-apple-darwin · jaic 0.47.0
  toolchain              stdlib from checkout
  front end                 25 ms   45%
  compile-time code        0.9 ms    2%
  prepare output           2.1 ms    4%
  codegen                  9.3 ms   17%  cranelift 0.134.4 · 10 threads
  link                      18 ms   33%  ld 27106.1 (Apple)
  output                 target/out/host/debug/users
✓ built debug [unoptimized] in 0.06 s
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
  toolchain              stdlib from checkout
  build.jai                 34 ms   22%  build script
    compile                 18 ms   11%
    run                     16 ms   10%
  hello                    121 ms   78%
    parse                  7.2 ms    5%
    type check              69 ms   44%
    compile-time code      0.5 ms   <1%
    codegen                 12 ms    8%  cranelift 0.134.4 · 10 threads
    link                    33 ms   21%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.11 s
  running    target/out/host/debug/hello
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
❯ hello  test · 1 test · 1 threads
  ✓ greets_by_name               59 ms
✓ 1 passed in 0.06 s
```
