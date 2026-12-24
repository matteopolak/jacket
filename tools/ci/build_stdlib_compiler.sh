#!/usr/bin/env bash
# The programs the `stdlib-runtime` legs run: built by `stdlib-build` for the Linux legs and in the leg itself on a Mac
# (and by `images-ui-intel`).
set -euo pipefail
cargo build --locked -p jaic-cli -p jailint
cargo build --locked --release -p jaic-cli -p jacket
target/debug/jaic jaifmt/main.jai -O2 -exe target/jaifmt
