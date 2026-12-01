# README terminal captures

`jacket doc` runs these blocks and writes each `svg=` block as an image beside this file for the README.

```console cwd=../../examples/readme/users svg=users cache
$ jacket run users.jai
   Toolchain jaic 0.42.0, debug profile, aarch64-apple-darwin
   Compiling users (users.jai)
     Backend cranelift 0.134.4
    Finished debug [unoptimized] in 0.52s
     Running `target/out/host/debug/users`
Ada writes ["Jai", "C"]
{"name":"Grace","languages":[]}
```

```console cwd=../../examples/readme/new svg=new cache
$ jacket new hello
    Creating program `hello`
     Created jacket.toml, build.jai, main.jai
        Next cd hello && jacket run
```

```console cwd=../../examples/readme/hello svg=run cache
$ jacket run
   Toolchain jaic 0.42.0, debug profile, aarch64-apple-darwin
   Compiling hello (build.jai)
     Backend cranelift 0.134.4
    Finished debug [unoptimized] in 0.32s
     Running `target/out/host/debug/hello`
Hello from hello!
```

```console cwd=../../examples/readme/hello svg=test cache
$ jacket test
    Starting 1 test
        PASS [   0.057s] greets_by_name
     Summary [   0.061s] 1 test run: 1 passed
```
