# Changing Text buffer

Notes for changing the code behind [Text buffer](../../../extensions/text-buffer.md).

- The piece table is in `module.jai` and undo is in `history.jai`.
- New merge rule: edit `merge_into` in `history.jai`, and keep `mergeable` in step.
- Tests: `jacket test --path stdlib/Extensions/Text_Buffer`.
