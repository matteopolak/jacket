# Changing Io_Uring

Notes for changing the code behind [Io_Uring](../../../extensions/io-uring.md).

- Regenerate bindings with `PYTHONPATH=tools python3 tools/generators/gen_io_uring.py`. Use `--header FILE` for a newer header and `--check` for staleness. Move the pin by changing `TAG` and `SHA256` in the script. It has no libclang and stops with a message on C it cannot parse. `ENUM_TYPES`, `ENUM_PREFIXES`, `MACRO_WIDTH`, `MACRO_SIGNED` and `EXTERNAL_STRUCTS` tune it.
- New helpers go in `ring.jai` and stay thin. Policy belongs to the engine.
- The SQE array is mapped separately at `IORING_OFF_SQES`, and the ring size arithmetic mirrors the kernel. Change both sides together.
- Tests: `tests/raw.jai` skips with a message where io_uring is unusable. `tests/protocol.jai` tests the queue protocol over caller memory with a second thread.
