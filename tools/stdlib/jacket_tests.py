"""Find the `jacket` that goes with a compiler."""

from pathlib import Path

from toolkit.cli import default_jaic
from toolkit.host import exe_name


def jacket_binary(compiler=None, jacket=None):
    """The `jacket` to run: `jacket` when given (the `--jacket` flag), else the one beside `compiler` (it starts
    the jaic beside itself; default compiler: the debug jaic of the cargo target directory). Exits nowhere
    else: PATH is not searched, so the tests never run an installed jacket by accident.

    For example `jacket_binary(Path("target/release/jaic"))` is `target/release/jacket`."""
    if jacket is not None:
        path = Path(jacket)
    else:
        path = Path(compiler or default_jaic()).resolve().with_name(exe_name("jacket"))
    if not path.is_file():
        raise FileNotFoundError(
            f"{path} does not exist: build it with `cargo build -p jacket -p jaic-cli`, or pass --jacket"
        )
    return path


__all__ = ["jacket_binary"]
