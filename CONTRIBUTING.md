# Contributing

This project does not accept pull requests. Reviewing outside code takes longer than writing the change, so pull requests are closed without review.

Issues are welcome: [open one](https://github.com/matteopolak/jacket/issues/new/choose).

- **Bug reports.** A program jaic, jailsp, jaifmt, jailint or the playground gets wrong. The smallest program that shows it is the most useful part; say what you expect, with a public source if you have one.
- **Feature requests.** Missing language behaviour, stdlib modules, tool features or lints, with the project that needs them.
- **Anything else.** Questions, docs that are wrong or unclear, projects that fail to build. Use a blank issue.

Work only from public sources. Do not paste code from a non-public source in issues. Describing what you see with your own program is fine.

We work only from public sources: public Jai code, public videos and talks, and public posts. Behaviour is implemented from those, [our own docs](docs/) and tests. External native libraries' public headers and documentation may be used for bindings.

Maintainers: the dev commands are [`just` recipes](docs/maintainers/tools/development.md): `just fmt`, `just lint`, `just test`, and `just check` (what CI's format and lint steps run, plus the VS Code generated-file checks). `just hooks` enables a [pre-commit hook](docs/maintainers/tools/development.md) that checks the staged Jai and Rust files.
