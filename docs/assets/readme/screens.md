# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
> users  aarch64-apple-darwin . jaic 0.45.0
  toolchain          custom stdlib, development build
  front end            267 ms   73%
  compile-time code    8.1 ms    2%
  prepare output       8.4 ms    2%
  codegen               47 ms   13%  cranelift 0.134.4 . 10 threads
  link                  36 ms   10%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/users
+ built debug [unoptimized] in 0.39 s
  running    target/out/host/debug/users
Ada writes ["Jai", "C"]
{"name":"Grace","languages":[]}
```

```console cwd=../../examples/readme/new svg=new cache
$ jacket new hello
> hello  new program
  created    jacket.toml
  created    build.jai
  created    main.jai
  next       cd hello && jacket run
+ created hello
```

```console cwd=../../examples/readme/hello svg=run cache
$ jacket run
> hello  aarch64-apple-darwin . jaic 0.45.0
  toolchain          custom stdlib, development build
  build script         194 ms   41%
  front end            199 ms   42%
  compile-time code    5.0 ms    1%
  compile-time code    0.8 ms   <1%
  codegen               32 ms    7%  cranelift 0.134.4 . 10 threads
  link                  38 ms    8%  /usr/bin/cc 21.0.0
  output             target/out/host/debug/hello
+ built debug [unoptimized] in 0.47 s
  running    target/out/host/debug/hello
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
> hello  test . 1 test . 1 threads
  + greets_by_name               63 ms
+ 1 passed in 0.07 s
```
