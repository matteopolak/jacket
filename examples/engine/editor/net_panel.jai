// The adapter between the toolbar's "Host / Join" buttons and the engine's Net module. The editor
// only needs four things from networking, so they are four small procedures here; if Net's API
// changes, this is the one file that follows it.

Net_Mod :: #import,dir "../modules/Net";

// Starts hosting this game on a UDP port. Returns an error message, empty when hosting started.
editor_net_host :: (ed: *Editor, port: int) -> string {
    if ed.net return "already networked: stop first";
    if port <= 0 || port > 65535 return "the port must be 1 to 65535";

    ed.net = Net_Mod.net_host(ed.game, .{ port = cast(u16) port });
    if !ed.net return "could not start the server";

    log("Hosting on port %", port);

    return "";
}

// Joins a server at "host:port". Returns an error message, empty when the join began.
editor_net_join :: (ed: *Editor, address: string) -> string {
    if ed.net return "already networked: stop first";
    if !address.count return "type the server's address first";

    ed.net = Net_Mod.net_join(ed.game, address, .{});
    if !ed.net return "could not open a connection";

    log("Joining %", address);

    return "";
}

// Leaves or stops the session.
editor_net_stop :: (ed: *Editor) {
    if !ed.net return;

    Net_Mod.net_close(ed.net);
    ed.net = null;
}

// A short line about the session for the toolbar.
editor_net_status :: (ed: *Editor) -> string {
    if !ed.net return "offline";

    role := ifx ed.net.role == .SERVER then "hosting" else "client";
    return tprint("% (%)", role, ed.net.state);
}
