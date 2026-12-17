# Changing WebSocket

Notes for changing the code behind [WebSocket](../../../extensions/websocket.md).

- Framing, UTF-8 and limits live in `module.jai`. Extension and key parsing is in `handshake.jai`. HTTP integration, ownership and fiber I/O are in `connection.jai`.
- Add malformed-wire regressions before changing state transitions.
- Preserve pending bytes and the active TLS link when changing the Http handoff.
- Keep history bounded in both directions, and test dependent messages across flush boundaries when modifying Deflate.
