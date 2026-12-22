# jaic (with its code generation library), jacket, jailsp and jailint, built with the LLVM 23 backend and
# installed next to `stdlib/` the way the release archives lay them out (see docs/maintainers/tools/releases.md).
{
  lib,
  stdenv,
  makeRustPlatform,
  makeWrapper,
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
  # What `jaic` runs: `cc` as the linker driver, `ar` for static libraries and, on
  # macOS, `dsymutil` for debug information. Appended to PATH so a user's own `cc` wins.
  # On macOS the wrapper also sets `JAIC_LINKER` to that `cc`: without it jaic runs the `ld` of the
  # selected Xcode, and the nix build has an SDK in `DEVELOPER_DIR` but no Xcode.
  toolPath = lib.makeBinPath (
    [
      stdenv.cc
      stdenv.cc.bintools
    ]
    ++ lib.optional stdenv.hostPlatform.isDarwin llvmPackages.llvm
  );
  libclang = "${lib.getLib llvmPackages.libclang}/lib/libclang${stdenv.hostPlatform.extensions.sharedLibrary}";
in
rustPlatform.buildRustPackage {
  pname = "jaic";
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
    makeWrapper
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
    # The stdlib's own tests and fixtures (stdlib/**/tests) are not part of a module.
    find $dir/stdlib -type d -name tests -prune -exec rm -rf {} +
    # `jacket debugger` prints the paths of the visualizers beside the real executable.
    cp -R editors/debugger $dir/debugger
    rm -rf $dir/debugger/__pycache__
    makeWrapper $dir/jaic $out/bin/jaic \
      --set-default JAI_LIBCLANG ${libclang} \
      ${lib.optionalString stdenv.hostPlatform.isDarwin "--set-default JAIC_LINKER ${stdenv.cc}/bin/cc"} \
      --suffix PATH : ${toolPath}
    makeWrapper $dir/jacket $out/bin/jacket
    makeWrapper $dir/jailsp $out/bin/jailsp
    makeWrapper $dir/jailint $out/bin/jailint
  '';

  # Run and natively build two programs with the installed wrapper, outside the source tree.
  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    # jaic unpacks its crash runtime into a cache folder on first use; the build's HOME is read-only.
    export JAIC_CACHE_DIR=$TMPDIR/jaic-cache
    work=$(mktemp -d)
    cp examples/compile-time-record/main.jai $work/record.jai
    printf '#import "Basic";\nmain :: () { print("hello from nix\\n"); }\n' > $work/hello.jai
    pushd $work
    status=0; $out/bin/jaic record.jai -interp || status=$?
    test "$status" = 42
    $out/bin/jaic hello.jai -interp | grep -qx 'hello from nix'
    $out/bin/jailint -D warnings hello.jai
    $out/bin/jacket version | grep -q jacket
    test -f $out/libexec/jaic/debugger/jai.natvis
    $out/bin/jaic hello.jai -exe hello
    ./hello | grep -qx 'hello from nix'
    $out/bin/jaic record.jai -exe record
    status=0; ./record || status=$?
    test "$status" = 42
    popd
    runHook postInstallCheck
  '';

  passthru = { inherit llvmPackages; };

  meta = {
    description = "Independent compiler for the Jai programming language";
    homepage = "https://github.com/matteopolak/jacket";
    mainProgram = "jaic";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
}
