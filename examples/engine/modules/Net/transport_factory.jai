// Makes the transport a config asks for, when none is given.

// A listener for `net_host`: UDP on `config.port`, or a WebSocket server when `config.kind` says so.
make_listener :: (config: Net_Config) -> *Transport {
    if config.kind == .WEBSOCKET return websocket_listener(config.bind_address, config.port);
    return udp_transport(config.bind_address, config.port);
}

// A client transport for `net_join`: WebSocket for `ws://` and `wss://` addresses (or `config.kind`), else UDP on an
// ephemeral local port.
make_client_transport :: (config: Net_Config, address: string) -> *Transport {
    if config.kind == .WEBSOCKET || begins_with(address, "ws://") || begins_with(address, "wss://") {
        return websocket_client();
    }

    return udp_transport("0.0.0.0", 0);
}
