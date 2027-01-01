# What a release archive holds, built from source: the toolchain of nix/toolchain.nix, the bindings
# generator `jaibindgen`, and the libraries jacket builds at their default versions, in
# bindings/<platform>/ beside stdlib/ (docs/tools/recipes.md#libraries-a-release-ships-built).
{
  lib,
  stdenv,
  callPackage,
  fetchurl,
  linkFarm,
  makeWrapper,
  python3,
  cmake,
  darwin,
  patchelf,
  openssl,
  pkg-config,
  rustToolchain,
  llvmPackages_23,
  alsa-lib,
  libdecor,
  libdrm,
  libgbm,
  libglvnd,
  libpulseaudio,
  libusb1,
  libxkbcommon,
  pipewire,
  udev,
  wayland,
  wayland-protocols,
  wayland-scanner,
  libx11,
  libxcb,
  libxcursor,
  libxext,
  libxfixes,
  libxi,
  libxinerama,
  libxrandr,
  libxscrnsaver,
  libxtst,
}:
let
  llvmPackages = llvmPackages_23;
  toolchain = callPackage ./toolchain.nix { inherit rustToolchain; };
  sharedLibrary = stdenv.hostPlatform.extensions.sharedLibrary;
  # What the build reads as an LLVM install, and on macOS what the installed wrappers name.
  sdk = callPackage ./libclang.nix { };
  recipes = import ./recipe-sources.nix { inherit lib fetchurl linkFarm; };
  # What raylib and SDL3 are built against on Linux; both load the libraries of the running
  # system at run time.
  windowLibraries = lib.optionals stdenv.hostPlatform.isLinux [
    alsa-lib
    libdecor
    libdrm
    libgbm
    libglvnd
    libpulseaudio
    libusb1
    libxkbcommon
    pipewire
    udev
    wayland
    wayland-protocols
    libx11
    libxcb
    libxcursor
    libxext
    libxfixes
    libxi
    libxinerama
    libxrandr
    libxscrnsaver
    libxtst
  ];
  # What `jaic` runs: `cc` as the linker driver, `ar` for static libraries and, on
  # macOS, `dsymutil` for debug information. Appended to PATH so a user's own `cc` wins.
  # On macOS the wrapper also sets `JAIC_LINKER` to that `cc`: without it jaic runs the `ld` of the
  # selected Xcode, and the nix build has an SDK in `DEVELOPER_DIR` but no Xcode.
  # macOS has the toolchain's clang in its closure through `cc` anyway. On Linux it would add a
  # gigabyte that only bindings generation uses, so there the user installs it.
  libclangDefault = lib.optionalString stdenv.hostPlatform.isDarwin "--set-default JACKET_LIBCLANG_PREFIX ${sdk}";
  # The name the release archives give this system, which `native-libs/` is read by.
  platform = "${if stdenv.hostPlatform.isLinux then "linux" else "macos"}-${
    if stdenv.hostPlatform.isAarch64 then "arm64" else "x64"
  }";
  toolPath = lib.makeBinPath (
    [
      stdenv.cc
      stdenv.cc.bintools
    ]
    ++ lib.optional stdenv.hostPlatform.isDarwin llvmPackages.llvm
  );
in
stdenv.mkDerivation {
  pname = "jaic";
  inherit (toolchain) version;

  # The generator, the scripts that build it and what they read, and the programs the check
  # compiles.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../stdlib
      ../examples/compile-time-record
      ../tools/bindings
      ../tools/ci/package_bindings_helpers.py
      ../tools/developer_checks
      ../tools/native_libs
      ../tools/toolkit
      ../tools/repo_output.py
      # The pinned LLVM version the scripts check the install against.
      ../.github/pins.json
    ];
  };

  nativeBuildInputs = [
    makeWrapper
    python3
    cmake
    pkg-config
  ]
  ++ lib.optionals stdenv.hostPlatform.isLinux [
    patchelf
    wayland-scanner
  ]
  # `codesign`, which making the generator move re-signs it with.
  ++ lib.optionals stdenv.hostPlatform.isDarwin [ darwin.sigtool ];
  # GameNetworkingSockets is built against OpenSSL's libcrypto on Linux.
  buildInputs = windowLibraries ++ lib.optional stdenv.hostPlatform.isLinux openssl;
  # CMake builds SDL3 from `jacket dep fill`; this package itself has nothing to configure.
  dontUseCmakeConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    dir=$out/libexec/jaic
    mkdir -p $dir $out/bin
    cp -R ${toolchain}/libexec/jaic/. $dir/
    chmod -R u+w $dir

    # jaic unpacks its crash runtime into a cache folder on first use; the build's HOME is read-only.
    export XDG_CACHE_HOME=$TMPDIR/cache JAIC_CACHE_DIR=$TMPDIR/jaic-cache
    ${lib.optionalString stdenv.hostPlatform.isDarwin ''
      # No Xcode in the build: link with the toolchain's compiler, as the installed jaic does.
      export JAIC_LINKER=${stdenv.cc}/bin/cc
      # jacket reads the SDK through a developer folder with an `ld` and a `libclang`, which nixpkgs'
      # SDK lacks. A copy of it with both, as the compiler wrapper finds its SDK there too.
      cp -as "''${DEVELOPER_DIR:?}" $TMPDIR/developer
      chmod -R u+w $TMPDIR/developer
      export DEVELOPER_DIR=$TMPDIR/developer
      usr=$DEVELOPER_DIR/Toolchains/XcodeDefault.xctoolchain/usr
      mkdir -p $usr/lib
      ln -s ${stdenv.cc}/bin/ld $usr/bin/ld
      ln -s ${lib.getLib llvmPackages.libclang}/lib/libclang${sharedLibrary} $usr/lib/
    ''}
    ${lib.concatMapStrings (source: ''
      tree=$XDG_CACHE_HOME/jacket/recipes/sources/${source.name}/${source.version}/${builtins.substring 0 24 source.sha256}
      mkdir -p "$(dirname "$tree")"
      ${
        if source ? folder then
          ''
            cp -rL ${source.folder} "$tree"
            chmod -R u+w "$tree"
          ''
        else
          ''
            mkdir -p $TMPDIR/unpack/${source.name}
            tar -xf ${source.archive} -C $TMPDIR/unpack/${source.name}
            mv $TMPDIR/unpack/${source.name}/${source.root} "$tree"
          ''
      }
    '') recipes.sources}
    # The build script links against the developer copy of libclang it puts into the source
    # tree's stdlib/.
    JAIC_STDLIB=$PWD/stdlib LLVM_PREFIX=${sdk} \
      python3 tools/bindings/build_generator.py --jaic $dir/jaic --out $dir --release
    # What a program that calls `generate_bindings` loads, where jaic looks for it.
    python3 tools/ci/package_bindings_helpers.py --platform ${platform} --llvm-prefix ${sdk} \
      --out $dir/native-libs/${platform}
    LLVM_PREFIX=${sdk} JACKET_BINDGEN=$dir/jaibindgen $dir/jacket dep fill ${lib.concatStringsSep " " recipes.names} --out $dir/bindings

    # Both find the linker: `jacket build` starts the jaic beside it, not the wrapper.
    for tool in jaic jacket; do
      makeWrapper $dir/$tool $out/bin/$tool \
        ${lib.optionalString stdenv.hostPlatform.isDarwin "--set-default JAIC_LINKER ${stdenv.cc}/bin/cc"} \
        ${libclangDefault} \
        --suffix PATH : ${toolPath}
    done
    makeWrapper $dir/jailsp $out/bin/jailsp
    makeWrapper $dir/jailint $out/bin/jailint
    runHook postInstall
  '';

  # Run and natively build programs with the installed wrappers, outside the source tree.
  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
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
    # As installed, with no compiler on PATH: the wrappers alone find the linker.
    bare=$(mktemp -d)
    cp $work/hello.jai $bare/
    pushd $bare
    env -i HOME=$bare TMPDIR=$TMPDIR $out/bin/jaic hello.jai -exe by-jaic
    ./by-jaic | grep -qx 'hello from nix'
    env -i HOME=$bare TMPDIR=$TMPDIR $out/bin/jacket new app --no-git
    (cd app && env -i HOME=$bare TMPDIR=$TMPDIR $out/bin/jacket run)
    popd
    # A shipped library is used with no generator, download or cache.
    test -x $out/libexec/jaic/jaibindgen
    $out/libexec/jaic/jaibindgen --help | grep -q libclang
    mkdir $work/shipped && pushd $work/shipped
    printf '[package]\nname = "shipped"\n' > jacket.toml
    printf '#import "Basic";\n#import "Extensions/Bindings/LZ4";\nmain :: () { print("%%\\n", to_string(LZ4_versionString())); }\n' > main.jai
    export XDG_CACHE_HOME=$PWD/cache
    JACKET_BINDGEN=$PWD/no-generator $out/bin/jacket run main.jai | grep -q '^1\.'
    popd
    ${lib.optionalString stdenv.hostPlatform.isLinux ''
      # Generating bindings needs a libclang, which the user installs: without one the error says
      # how, and with the flake's `libclang` output named it works.
      export XDG_CACHE_HOME=$work/generate
      mkdir -p $XDG_CACHE_HOME/jacket/recipes
      cp -R $TMPDIR/cache/jacket/recipes/sources $XDG_CACHE_HOME/jacket/recipes/
      status=0; $out/bin/jacket dep fill lz4 --out $work/none 2> $work/error || status=$?
      test "$status" != 0
      grep -q 'nix build github:matteopolak/jacket#libclang' $work/error
      JACKET_LIBCLANG_PREFIX=${sdk} $out/bin/jacket dep fill lz4 --out $work/some
      test -n "$(find $work/some -name module.jai)"
    ''}
    # A program that generates bindings itself needs the compiler's helper library, which says
    # the same without a libclang.
    mkdir $work/meta && pushd $work/meta
    printf 'int answer(void);\n' > answer.h
    printf '#import "Basic";\nGenerator :: #import "Bindings_Generator";\n#run {\n    options: Generator.Generate_Bindings_Options;\n    array_add(*options.source_files, "answer.h");\n    print("generated %%\\n", Generator.generate_bindings(options, "answer.jai"));\n}\nmain :: () {}\n' > main.jai
    ${lib.optionalString stdenv.hostPlatform.isLinux ''
      $out/bin/jaic main.jai -interp > said 2>&1 || true
      grep -q 'nix build github:matteopolak/jacket#libclang' said || { cat said; false; }
    ''}
    JACKET_LIBCLANG_PREFIX=${sdk} $out/bin/jaic main.jai -interp > said 2>&1 || true
    grep -qx 'generated true' said || { cat said; false; }
    popd
    runHook postInstallCheck
  '';

  # What only bindings generation reads stays out of what installing the package downloads.
  disallowedRequisites = lib.optionals stdenv.hostPlatform.isLinux [
    sdk
    (lib.getLib llvmPackages.libclang)
    llvmPackages.clang
  ];

  passthru = { inherit llvmPackages toolchain; };

  meta = {
    description = "Independent compiler for the Jai programming language";
    homepage = "https://github.com/matteopolak/jacket";
    mainProgram = "jaic";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
}
