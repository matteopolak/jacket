# Games for the Steam Deck

A Steam Deck is an x86-64 Linux machine, so there is no Deck target: you ship a Linux build. The things to get right are the libraries it runs against and how it behaves in game mode.

None of this has been tried on a real Deck. It is checked against Valve's runtime container with gamescope at 1280x800, so the GPU driver, frame rate, Steam Input, the on-screen keyboard, suspend and resume and battery use are untested.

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
