#!/usr/bin/env bash
# Runs the packaged compiler (PACKAGE_DIR) outside the checkout: formatter, interpreter, linter, bindings
# generator, WebGPU, the shipped native libraries and, on a static-LLVM build, built executables.
# Needs NAME (the matrix leg), LLVM (the matrix's LLVM archive; empty for none), PACKAGE_DIR.
set -eo pipefail
exe=""
if [ "$RUNNER_OS" = "Windows" ]; then exe=".exe"; fi
work="$RUNNER_TEMP/smoke"
mkdir -p "$work"
cp examples/compile-time-record/main.jai "$work/main.jai"
jaic="$PWD/$PACKAGE_DIR/jaic$exe"
jailint="$PWD/$PACKAGE_DIR/jailint$exe"
jaifmt="$PWD/$PACKAGE_DIR/jaifmt$exe"
# jacket runs the bindings generator from beside itself.
test -x "$PWD/$PACKAGE_DIR/jaibindgen$exe" || { echo "the archive has no jaibindgen" >&2; exit 1; }
jacket="$PWD/$PACKAGE_DIR/jacket$exe"
cd "$work"
# `jacket debugger` finds the archive's debugger visualizers (docs/targets/debugger-visualizers.md).
"$jacket" debugger | tee debugger.out
grep -q "jai_lldb.py" debugger.out
# `jacket doc` builds a site with the archive's playground and needs nothing else (docs/tools/jacket-doc.md).
mkdir -p doclib/Hello
printf '// Hello.\n#import "Basic";\n\n// Says hi.\nhi :: () { print("hi\\n"); }\n' > doclib/Hello/module.jai
"$jacket" doc doclib --out docsite --no-test-examples
test -f docsite/playground.html
test -f docsite/runtime/jai_wasm.wasm
# Input without a final newline, as Homebrew's formula test sends it; the exit status
# is checked too (a crash prints nothing, which an output check alone could miss).
set +e
printf 'main::(){x:=1;}' | "$jaifmt" --stdin > fmt.out
status=$?
set -e
formatted="$(tr -d '\r' < fmt.out)"
echo "$formatted"
test "$status" = 0
test "$formatted" = "$(printf 'main :: () {\n    x := 1;\n}')"
# Built for the baseline x86-64 CPU, not this runner's: the archive runs on machines
# without AVX (the 0.4.1 jaifmt had AVX-512 and died with SIGILL on other runners).
# The `*_wide` byte searches are the exception: they are AVX2 and only reached through
# a table that picks them when the CPU has AVX2 (Extensions/Byte_Search).
if [ "$NAME" = "linux-x64" ]; then
  # To a file first: piped into the test, a failing objdump would look like a clean binary.
  objdump -d "$jaifmt" > jaifmt.asm
  if awk '/>:$/ { symbol = $0; next }
      symbol !~ /_wide/ && /%[yz]mm|\{%k[0-7]\}/ { print symbol; print; found = 1; exit }
      END { exit !found }' jaifmt.asm; then
    echo "jaifmt uses instructions beyond baseline x86-64"; exit 1
  fi
fi
set +e
"$jaic" main.jai -interp
status=$?
set -e
test "$status" = 42
# jailint finds the packaged stdlib next to itself.
"$jailint" -D warnings main.jai
# Bindings_Generator runs from the archive with the machine's libclang: its helper library is
# found without a checkout (#26, #27). Where the LLVM jaic was built with has no libclang (macOS
# x64), the one of the environment the release's generator is built in stands for it.
printf 'typedef struct Pair { int a; float b; } Pair;\n' > bindings.h
printf '%s\n' '#import "Basic";' '#import "Bindings_Generator";' '#import "Compiler";' \
  '#run {' '    set_build_options_dc(.{do_output = false});' '    options: Generate_Bindings_Options;' \
  '    array_add(*options.source_files, "bindings.h");' '    options.generate_library_declarations = false;' \
  '    assert(generate_bindings(options, "bindings.jai"));' '}' > generate.jai
(
  if [ -n "${DEVELOPER_TOOLS_LLVM_PREFIX:-}" ]; then
    for variable in $(compgen -e LLVM_SYS_); do unset "$variable"; done
    export LLVM_PREFIX="$DEVELOPER_TOOLS_LLVM_PREFIX"
  fi
  "$jaic" generate.jai
)
grep -q 'Pair :: struct' bindings.jai
if [ -n "$LLVM" ]; then
  "$jaic" main.jai -exe main
  set +e
  ./main$exe
  status=$?
  set -e
  test "$status" = 42
fi
# WebGPU programs need nothing beyond the archive: the triangle example links the
# packaged static wgpu-native, and `jaic -interp` loads the packaged shared one (exit 77:
# the runner has no GPU adapter, which still proves the library loaded).
cp "$GITHUB_WORKSPACE/examples/webgpu-triangle/main.jai" triangle.jai
cp "$GITHUB_WORKSPACE/stdlib/Extensions/WebGPU/tests/driven/headless.jai" .
if [ -n "$LLVM" ]; then
  "$jaic" triangle.jai -exe triangle
  ls -l triangle$exe
fi
set +e
"$jaic" headless.jai -interp
status=$?
set -e
test "$status" = 0 || test "$status" = 77
# Simp and the stb libraries need nothing beyond the archive either: `jaic -interp` loads
# the packaged shared libraries, and the built executable links the static ones.
cp "$GITHUB_WORKSPACE/stdlib/Simp/tests/image.jai" simp-image.jai
"$jaic" simp-image.jai -interp
if [ -n "$LLVM" ]; then
  "$jaic" simp-image.jai -exe simp-image
  ./simp-image$exe
fi
# The other shipped libraries, with the stdlib's own runtime tests: FreeType (a BDF font
# in memory), Dear ImGui (frames with no window), MojoShader (bytecode to GLSL), and on
# Windows x64 SDL2 (its import library and DLL from the official release).
# Sound_Player's own device test also runs without a device (jai_audio_output).
libs=(stdlib/freetype/tests/bdf-glyph.jai stdlib/ImGui/tests/headless-frames.jai stdlib/MojoShader/tests/translate.jai stdlib/Sound_Player/tests/public-lifecycle.jai)
if [ "$NAME" = "windows-x64" ]; then libs+=(stdlib/SDL/tests/geometry-timer.jai); fi
for lib_path in "${libs[@]}"; do
  lib_test=$(basename "$lib_path" .jai)
  cp "$GITHUB_WORKSPACE/$lib_path" .
  "$jaic" "$lib_test.jai" -interp
  if [ -n "$LLVM" ]; then
    "$jaic" "$lib_test.jai" -exe "$lib_test"
    # Executables load SDL2.dll from their own directory.
    if [ -f "$GITHUB_WORKSPACE/$PACKAGE_DIR/native-libs/$NAME/SDL2.dll" ]; then
      cp "$GITHUB_WORKSPACE/$PACKAGE_DIR/native-libs/$NAME/SDL2.dll" .
    fi
    "./$lib_test$exe"
  fi
done
# A wasm program links the FreeType and HarfBuzz the archive carries for both widths; a missing archive fails
# the link (native-libs/wasm-wasm32, wasm-wasm64).
printf '%s\n' '#import "freetype";' '#import "harfbuzz";' 'main :: () {' '    library: FT_Library;' \
  '    FT_Init_FreeType(*library);' '    hb_buffer_destroy(hb_buffer_create());' '}' > wasm-text.jai
# The static LLVM of macOS x64 has no wasm-ld: it comes from the environment the generator is built in.
if [ -n "$LLVM" ]; then
  for width in 32 64; do
    PATH="$PATH${DEVELOPER_TOOLS_LLVM_PREFIX:+:$DEVELOPER_TOOLS_LLVM_PREFIX/bin}" \
      "$jaic" wasm-text.jai -target "wasm$width-wasip1" -exe "wasm-text-$width"
  done
fi
# The allocator (rpmalloc and the callback context it binds; macOS and Linux) and, on
# Linux, the X11 clipboard library, which needs a display to run, so it is only linked.
if [ "$RUNNER_OS" != "Windows" ]; then
  cp "$GITHUB_WORKSPACE/tools/ci/native-smoke/rpmalloc.jai" rpmalloc-smoke.jai
  "$jaic" rpmalloc-smoke.jai -interp
  if [ -n "$LLVM" ]; then
    "$jaic" rpmalloc-smoke.jai -exe rpmalloc-smoke
    ./rpmalloc-smoke
  fi
fi
if [ "$RUNNER_OS" = "Linux" ] && [ -n "$LLVM" ]; then
  cp "$GITHUB_WORKSPACE/tools/ci/native-smoke/clipboard.jai" clipboard-link.jai
  "$jaic" clipboard-link.jai -exe clipboard-link
fi
# Windows without Clang on PATH, where Git's coreutils `link` is in /usr/bin: jaic
# skips it and links with Visual Studio's link.exe (0.4.2: `link: extra operand`).
if [ "$RUNNER_OS" = "Windows" ]; then
  (
    PATH="$(echo "$PATH" | tr ':' '\n' | grep -vi llvm | paste -sd:)"
    export PATH
    which -a link
    "$jaic" simp-image.jai -exe simp-image-msvc
    ./simp-image-msvc.exe
  )
fi
# (`! cmd` would not stop the script: `set -e` ignores a negated command.)
#
# LLVM is in the code generation library beside jaic (opened on the first build that writes
# native code), so jaic itself links no LLVM and the library carries all of it, statically.
case "$RUNNER_OS" in
  macOS) backend="${jaic%/*}/libjaic_backend.dylib" ;;
  Windows) backend="${jaic%/*}/jaic_backend.dll" ;;
  *) backend="${jaic%/*}/libjaic_backend.so" ;;
esac
if [ -n "$LLVM" ]; then test -f "$backend" || { echo "the archive has no $backend"; exit 1; }; fi
if [ "$RUNNER_OS" = "macOS" ]; then
  images=("$jaic")
  if [ -f "$backend" ]; then images+=("$backend"); fi
  bash "$GITHUB_WORKSPACE/tools/ci/macos_links_only_system.sh" "${images[@]}"
fi
if [ "$RUNNER_OS" = "Linux" ]; then
  for image in "$jaic" "$backend"; do
    [ -f "$image" ] || continue
    ldd "$image"
    if ldd "$image" | grep -i llvm; then echo "$image links a shared LLVM"; exit 1; fi
  done
  # Every executable and library in the archive, jaifmt and the native libraries included,
  # asks only for glibc versions the oldest supported system has.
  python3 "$GITHUB_WORKSPACE/tools/ci/check_glibc_floor.py" "$GITHUB_WORKSPACE/$PACKAGE_DIR"
fi
# A packaged build never reads the stdlib of the checkout it was built from: a lone copy of jaic,
# with no stdlib beside it, fails and does not name the checkout.
lone="$RUNNER_TEMP/lone-jaic"
mkdir -p "$lone"
cp "$jaic" "$lone/jaic$exe"
set +e
(cd "$work" && env -u JAIC_STDLIB "$lone/jaic$exe" -print_stdlib > lone.out 2>&1)
status=$?
set -e
sed 's|\\|/|g' "$work/lone.out" > "$work/lone.norm"
cat "$work/lone.norm"
test "$status" != 0
grep -q "cannot find the standard library" "$work/lone.norm"
if grep -qF "${GITHUB_WORKSPACE//\\//}" "$work/lone.norm"; then
  echo "the packaged jaic names the checkout it was built from"; exit 1
fi
# Installed the usual way: unpacked elsewhere and linked from a bin folder. The stdlib is
# found beside the real executable, never in a checkout.
if [ "$RUNNER_OS" != "Windows" ]; then
  cp -R "$GITHUB_WORKSPACE/$PACKAGE_DIR" "$RUNNER_TEMP/opt-jaic"
  mkdir -p "$RUNNER_TEMP/bin"
  ln -s "$RUNNER_TEMP/opt-jaic/jaic" "$RUNNER_TEMP/bin/jaic"
  set +e
  "$RUNNER_TEMP/bin/jaic" main.jai -interp
  status=$?
  # The native libraries are found beside the real stdlib behind the symlink.
  "$RUNNER_TEMP/bin/jaic" simp-image.jai -interp
  simp_status=$?
  # A build through the symlink finds the code generation library beside the real jaic.
  link_build_status=0
  if [ -n "$LLVM" ]; then
    "$RUNNER_TEMP/bin/jaic" main.jai -exe via-link
    link_build_status=$?
  fi
  # jaifmt is self-contained: it needs neither the stdlib nor a checkout.
  ln -s "$RUNNER_TEMP/opt-jaic/jaifmt" "$RUNNER_TEMP/bin/jaifmt"
  linked_fmt="$(printf 'main::(){x:=1;}' | "$RUNNER_TEMP/bin/jaifmt" --stdin)"
  fmt_status=$?
  set -e
  test "$status" = 42
  test "$simp_status" = 0
  test "$link_build_status" = 0
  test "$fmt_status" = 0
  test "$linked_fmt" = "$formatted"
fi
