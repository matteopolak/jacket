#!/usr/bin/env python3
"""Stages an engine game for the browser: the page (examples/engine/web), the jaic browser engine and
its glue from a browser bundle, and files.json holding the game's sources and the engine modules.

    python3 tools/browser/build_scripting_wasm.py --release --output target/web-bundle
    python3 examples/engine/tools/web_stage.py --bundle target/web-bundle --game games/hello/main.jai --out target/engine-web
    python3 -m http.server -d target/engine-web 8000   # then open http://localhost:8000
"""
import argparse
import json
import shutil
from pathlib import Path

ENGINE = Path(__file__).resolve().parents[1]
GLUE = ("jai_wasm.wasm", "engine.mjs", "webgpu_host.mjs", "webgpu_bindings.generated.mjs", "canvas_input.mjs", "audio_host.mjs",
        "websocket_host.mjs")


def sources(game: Path) -> dict:
    """Every .jai file of the engine's modules and of the game's own folder, by path from the engine root."""
    files = {}
    for root in (ENGINE / "modules", game.parent):
        for path in sorted(root.rglob("*.jai")):
            files[path.relative_to(ENGINE).as_posix()] = path.read_text()
    return files


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bundle", required=True, type=Path, help="a browser bundle (build_scripting_wasm.py --output)")
    parser.add_argument("--game", default="games/hello/main.jai", help="the game's main file, from examples/engine")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()

    game = (ENGINE / args.game).resolve()
    args.out.mkdir(parents=True, exist_ok=True)
    for name in GLUE:
        shutil.copy2(args.bundle / name, args.out / name)
    for page in (ENGINE / "web").iterdir():
        shutil.copy2(page, args.out / page.name)

    staged = {"main": game.relative_to(ENGINE).as_posix(), "files": sources(game)}
    (args.out / "files.json").write_text(json.dumps(staged))
    print(f"staged {staged['main']} with {len(staged['files'])} files in {args.out}")


if __name__ == "__main__":
    main()
