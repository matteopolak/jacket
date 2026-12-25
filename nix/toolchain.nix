# jaic (with its code generation library), jacket, jailsp and jailint, built with the LLVM 23 backend and
# installed in libexec/jaic next to `stdlib/` the way the release archives lay them out
# (see docs/maintainers/tools/releases.md). nix/jaic.nix adds the rest of a release to it.
{
  lib,
  stdenv,
  makeRustPlatform,
  rustToolchain,
  llvmPackages_23,
  libffi,
  libxml2,
  ncurses,
  zlib,
  zstd,
}:
let
  llvmPackages = llvmPackages_23;
  # llvm-sys reads LLVM_SYS_<major><minor>_PREFIX.
  llvmSysVar = "LLVM_SYS_${lib.versions.major llvmPackages.llvm.version}${lib.versions.minor llvmPackages.llvm.version}_PREFIX";
  rustPlatform = makeRustPlatform {
    cargo = rustToolchain;
    rustc = rustToolchain;
  };
in
rustPlatform.buildRustPackage {
  pname = "jaic-toolchain";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;

  # Only what the build and the smoke test read. `.cargo/config.toml` is left out: its
  # crate publish-age policy guards dependency updates and needs crates.io, while this
  # build is offline against the locked, vendored crates.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../stdlib
      ../bindings/any
      ../examples
      # A workspace member: cargo reads its manifest even though no build here uses it.
      ../tools/rust-spacing
      # jaic-native embeds the natvis file in every PDB it links; the archives also ship the
      # debugger visualizers, which `jacket debugger` points at.
      ../editors/debugger
      # jaic-syntax embeds the source catalogues that `Sources:` lines link to.
      ../docs/sources/code.md
      ../docs/sources/videos.md
      ../docs/sources/posts.md
      ../docs/sources/specs.md
      # jacket embeds the recipes of the libraries it binds, and the C headers a WebAssembly
      # build of one compiles against.
      ../tools/bindings/recipes
      ../tools/native_libs/wasm/cxx
      ../tools/native_libs/wasm/sjlj.c
      # jailint embeds each rule's `bad.jai` to show on its documentation page.
      (lib.fileset.fileFilter (file: file.name == "bad.jai") ../tests/lint)
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;
  # jaic writes native code through `libjaic_backend`, a library it opens on the first build
  # that needs it, so `-check`, `-interp` and the other tools never load LLVM
  # (crates/jaic-backend/src/lib.rs). `--no-default-features` turns off jaic's in-process LLVM;
  # jailint keeps the feature its binary needs.
  cargoBuildFlags = [
    "-p"
    "jaic-cli"
    "-p"
    "jaic-backend"
    "-p"
    "jacket"
    "-p"
    "jai-language-server"
    "-p"
    "jailint"
    "--no-default-features"
    "--features"
    "jaic-cli/lazy-llvm,jaic-backend/dynamic,jailint/cli"
  ];
  # The workspace tests need the repository's test corpus and host tools; the install
  # check below exercises the packaged compiler instead.
  doCheck = false;
  # cargo-auditable is built for nixpkgs' stable Cargo, not the pinned toolchain.
  auditable = false;

  nativeBuildInputs = [
    llvmPackages.llvm.dev
  ];
  buildInputs = [
    llvmPackages.llvm
    libffi
    libxml2
    ncurses
    zlib
    zstd
  ];
  # llvm-sys runs `$<llvm-sys variable>/bin/llvm-config`.
  env = {
    ${llvmSysVar} = "${llvmPackages.llvm.dev}";
    LLVM_PREFIX = "${llvmPackages.llvm.dev}";
  };

  # jaic looks for its standard library in `stdlib/` next to the executable, and
  # its bootstrap is `stdlib/prelude/module.jai`, so binaries live beside the library.
  # bin/ holds wrappers, which exec the real path, so that lookup still works.
  postInstall = ''
    dir=$out/libexec/jaic
    mkdir -p $dir
    mv $out/bin/jaic $out/bin/jacket $out/bin/jailsp $out/bin/jailint $dir/
    # jaic opens the code generation library from beside its executable.
    mv $out/lib/libjaic_backend* $dir/
    cp -R stdlib $dir/
    # The declarations its modules import of the libraries jacket builds, for every platform.
    mkdir $dir/bindings
    cp -R bindings/any $dir/bindings/any
    # The stdlib's own tests and fixtures (stdlib/**/tests) are not part of a module.
    find $dir/stdlib -type d -name tests -prune -exec rm -rf {} +
    # `jacket debugger` prints the paths of the visualizers beside the real executable.
    cp -R editors/debugger $dir/debugger
    rm -rf $dir/debugger/__pycache__
  '';

  passthru = { inherit llvmPackages; };

  meta.platforms = lib.platforms.linux ++ lib.platforms.darwin;
}
