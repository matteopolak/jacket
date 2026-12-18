# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
❯ users  aarch64-apple-darwin · jaic 0.46.1
  toolchain          custom stdlib
  front end             56 ms   34%
  compile-time code    1.4 ms    1%
  prepare output       5.5 ms    3%
  codegen               43 ms   26%  cranelift 0.134.4 · 10 threads
  link                  58 ms   35%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/users
✓ built debug [unoptimized] in 0.18 s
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
❯ hello  aarch64-apple-darwin · jaic 0.46.1
  toolchain          custom stdlib
  build script          23 ms   15%
  parse                1.6 ms    1%
  check                 72 ms   47%
  compile-time code    1.3 ms    1%
  codegen               10 ms    7%  cranelift 0.134.4 · 10 threads
  link                  46 ms   30%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/hello
✓ built debug [unoptimized] in 0.10 s
  running    target/out/host/debug/hello
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
❯ hello  test · 1 test · 1 threads
  ✓ greets_by_name               56 ms
✓ 1 passed in 0.06 s
```
