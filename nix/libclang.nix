# An LLVM install as jacket and the bindings generator read one: clang, its builtin headers,
# libclang, llvm-nm and llvm-ar under one prefix. `jacket dep` and `Bindings_Generator` take it from
# `JACKET_LIBCLANG_PREFIX`; the jaic package does not depend on it on Linux.
{
  lib,
  runCommand,
  stdenv,
  llvmPackages_23,
}:
let
  llvmPackages = llvmPackages_23;
in
runCommand "jaic-libclang" { meta.platforms = lib.platforms.linux ++ lib.platforms.darwin; } ''
  mkdir -p $out/bin $out/include $out/lib/clang
  ln -s ${llvmPackages.clang}/bin/clang $out/bin/clang
  ln -s ${llvmPackages.llvm}/bin/llvm-nm $out/bin/llvm-nm
  # The package's build makes the generator's static helper with it.
  ln -s ${llvmPackages.llvm}/bin/llvm-ar $out/bin/llvm-ar
  ln -s ${lib.getDev llvmPackages.libclang}/include/clang-c $out/include/clang-c
  ln -s ${lib.getLib llvmPackages.libclang}/lib/libclang${stdenv.hostPlatform.extensions.sharedLibrary}* $out/lib/
  ln -s ${llvmPackages.clang}/resource-root $out/lib/clang/${lib.versions.major llvmPackages.llvm.version}
''
