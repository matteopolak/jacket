# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
❯ users  aarch64-apple-darwin · jaic 0.47.0
  toolchain              custom stdlib
  front end                 27 ms   43%
  compile-time code        0.9 ms    1%
  prepare output           2.6 ms    4%
  codegen                   11 ms   18%  cranelift 0.134.4 · 10 threads
  link                      21 ms   34%  ld 27106.1 (Apple) via cc 21.0.0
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
  toolchain              custom stdlib
  build.jai                 15 ms   20%  build script
    compile                5.9 ms    8%
    run                    9.5 ms   12%
  hello                     62 ms   80%
    parse                  1.2 ms    2%
    type check              36 ms   47%
    codegen                6.0 ms    8%  cranelift 0.134.4 · 10 threads
    link                    19 ms   24%  ld 27106.1 (Apple) via cc 21.0.0
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.06 s
  running    target/out/host/debug/hello
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
❯ hello  test · 1 test · 1 threads
  ✓ greets_by_name               64 ms
✓ 1 passed in 0.12 s
```
