# Games for the Steam Deck

A Steam Deck is an x86-64 Linux machine, so there is no Deck target: you ship a Linux build. What takes care is the set of libraries it runs against, and what a player holding one expects of a game.

None of this has been tried on a real Deck. It is checked in a stand-in made of the runtime container Valve publishes, gamescope at 1280x800, software Vulkan, a PulseAudio null sink and a virtual controller.

## Building

Valve recommends [Steam Linux Runtime 4.0](https://github.com/ValveSoftware/steam-runtime) for new native games. It has glibc 2.41, and programs can count on its X11, Vulkan, PulseAudio, ALSA and SDL2.

If `ldd --version` on your machine says 2.41 or older, `jacket build` is all you need. A newer machine can build a program that asks for symbols the runtime doesn't have, so there you build inside Valve's SDK container, with your installed toolchain mounted into it (put your version in place of `VERSION`):

```sh
docker run --rm -v "$PWD:/game" -w /game -v "$HOME/.local/share/jai/VERSION:/opt/jacket:ro" \
    registry.gitlab.steamos.cloud/steamrt/steamrt4/sdk /opt/jacket/jacket build
```

The older runtime, 3.0 (`sniper`), has glibc 2.31, which is too old for programs built with the released toolchain.

## In the game

Game mode runs one window at a time under gamescope. The engine's `run_game` and `run_app` from `Extensions/UI` open at the size of the screen there, and a program that makes its own window gets the same size from `fit_window_size` in `Extensions/Desktop`. If there is no Vulkan driver, start-up fails with an error naming what to install.

The engine reads the first [controller](../../examples/engine/README.md#controllers), and other programs can use the `Gamepad` module. `Extensions/UI` has no controller navigation, so a program built with it needs Steam's mouse and keyboard layout. Nothing opens the on-screen keyboard either; the player brings it up with Steam + X.

Valve asks for text at least 9 pixels high at 1280x800, and recommends 12. The engine's text is 16 by default. The small labels of the engine editor are under the minimum, since it is meant for a desktop.

The engine reopens the sound output if the device goes away and comes back.

## Checking a build

```sh
python3 tools/deck/run.py --jacket target/debug/jacket --jaic target/debug/jaic
```

This needs Docker. It builds the engine and UI examples, runs them in the stand-in and takes a screenshot of each, checking that every library they load is in the runtime and that controller input, resizes, focus changes, `SIGTERM` and a restarted sound server reach them. The `Steam Deck` workflow runs it weekly and when what it covers changes.

The controller is a virtual SDL device inside the program, so `uinput` and Steam Input are not covered, and the gamescope used is patched to run without a GPU. On a real Deck there is still the GPU driver and frame rate to check, along with Steam's controller layout, button glyphs, rumble and trackpads, the gyro (which nothing here reads), the on-screen keyboard, suspend and resume (above all whether sound and graphics come back) and battery use.
