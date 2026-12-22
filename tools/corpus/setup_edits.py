"""The `setup` entries of a corpus case that edit a file instead of starting a program:

    {"edit": "board.jai", "replace": "old text", "with": "new text"}
    {"append": "macos/core_audio.jai", "text": "OSStatus :: s32;\\n"}

They work on bytes, so a file keeps its line endings, and need no tool of the host.
"""

from pathlib import Path


class SetupError(Exception):
    """A `setup` entry that cannot be applied."""


def apply(step: dict, folder: Path, root: Path) -> None:
    """Applies `step` to a file named relative to `folder`, which must lie inside `root` once links are
    followed. `edit` replaces every occurrence of a text that must be there; `append` creates a missing file."""
    keys = set(step)

    if keys == {"edit", "replace", "with"} and step["replace"]:
        name = step["edit"]
    elif keys == {"append", "text"}:
        name = step["append"]
    else:
        raise SetupError('a step is a command list, {"edit", "replace", "with"} or {"append", "text"}')

    target = (folder / name).resolve()

    if not target.is_relative_to(root.resolve()):
        raise SetupError(f"{name} is outside the case's scratch copy")

    try:
        if "append" in step:
            with target.open("ab") as file:
                file.write(step["text"].encode())
            return

        data = target.read_bytes()
        old = step["replace"].encode()

        if old not in data:
            raise SetupError(f"{name} does not contain {step['replace']!r}")

        target.write_bytes(data.replace(old, step["with"].encode()))
    except OSError as error:
        raise SetupError(str(error)) from error
