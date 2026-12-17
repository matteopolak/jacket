# Changing Environment variables (the registry)

Notes for changing the code behind [Environment variables (the registry)](../../../tools/environment.md).

## Adding a variable

Add an entry to `vars!` in `env.rs`, then read the variable through its constant. The entry has:

- Its group: `Settings` for users, `Handoff` for one tool configuring another, `Testing` or `Standard`.
- Its readers.
- Its default.
- A one-sentence summary.

Regenerate the page:

```sh
PYTHONPATH=tools python3 tools/generators/generate_reference_docs.py
```

CI runs the generator with `--check` (`tools/generators/check_generated.py`), so a stale page fails. `crates/jacket-config/examples/env_reference.rs` renders the page. The registry needs only `jacket-config`, clippy for the lint and the generator script.
