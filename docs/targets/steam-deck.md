# Games for the Steam Deck

The Steam Deck is an x86-64 Linux machine, so `jacket build` for Linux is the build. There is no Deck target.

None of this has been tried on a real Deck. It was checked in a stand-in: the runtime container Valve publishes,
gamescope at 1280x800, software Vulkan, a PulseAudio null sink and a virtual controller.

## Build

Target [Steam Linux Runtime 4.0](https://github.com/ValveSoftware/steam-runtime), which Valve recommends for new
native games. It has glibc 2.41.

- **Your machine has glibc 2.41 or older** (`ldd --version`): a normal `jacket build` is enough.
- **Newer:** build inside Valve's SDK container, with your installed toolchain mounted into it:

  ```sh
  docker run --rm -v "$PWD:/game" -w /game -v "$HOME/.local/share/jai/VERSION:/opt/jacket:ro" \
      registry.gitlab.steamos.cloud/steamrt/steamrt4/sdk /opt/jacket/jacket build
  ```

The older runtime 3.0 (`sniper`) has glibc 2.31 and cannot run programs built with the released toolchain.

Programs use libraries the runtime has: X11, Vulkan, PulseAudio or ALSA, SDL2 for controllers.

## In the game

- **Screen:** `run_game` and `Extensions/UI` `run_app` open at the screen's size under gamescope. A program that
  makes its own window asks `fit_window_size` (`Extensions/Desktop`).
- **Text:** Valve asks that the smallest text be at least 9 pixels high at 1280x800, and recommends 12. The engine's
  default text is 16. The engine editor's small labels are under this: it is a desktop tool.
- **Controller:** the engine reads it ([controllers](../engine.md#controllers)), and `Gamepad` does for other
  programs. `Extensions/UI` has no controller navigation: a UI program on a Deck needs Steam's mouse and keyboard
  layout.
- **Text entry:** nothing opens the on-screen keyboard. The player opens it with Steam + X.
- **Graphics:** with no Vulkan driver, start-up fails with an error that says what to install.
- **Sound:** the engine reopens the output device when it goes away and comes back.

## Check a build

`tools/deck/run.py` builds the engine and UI examples and runs them in the stand-in, with a screenshot of each. It
needs Docker. The `Steam Deck` workflow runs it weekly and on changes to what it checks.

```sh
python3 tools/deck/run.py --jacket target/debug/jacket --jaic target/debug/jaic
```

It does not cover `uinput` or Steam Input: the controller is a virtual SDL device inside the program. The gamescope it
uses is patched to run without a GPU.

## To check on a Deck

- The GPU driver, and frame rate.
- Steam's controller layout, button glyphs, rumble and trackpads.
- Gyro, which nothing here reads.
- The on-screen keyboard.
- Suspend and resume, above all sound and the GPU afterwards.
- Battery use.
