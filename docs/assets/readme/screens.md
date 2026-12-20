# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
❯ users  aarch64-apple-darwin · jaic 0.47.0
  toolchain          custom stdlib
  front end             27 ms   35%
  compile-time code    1.0 ms    1%
  prepare output       2.2 ms    3%
  codegen              9.7 ms   13%  cranelift 0.134.4 · 10 threads
  link                  36 ms   48%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/users
✓ built debug [unoptimized] in 0.08 s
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
  toolchain          custom stdlib
  build script compile   5.7 ms    6%
  build script other   8.5 ms    9%
  parse                0.8 ms    1%
  check                 44 ms   48%
  compile-time code    0.6 ms    1%
  codegen              5.2 ms    6%  cranelift 0.134.4 · 10 threads
  link                  27 ms   29%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/hello
✓ built debug [unoptimized] in 0.06 s
  running    target/out/host/debug/hello
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
❯ hello  test · 1 test · 1 threads
  ✓ greets_by_name               67 ms
✓ 1 passed in 0.07 s
```
