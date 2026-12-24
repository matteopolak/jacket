// Run by tools/bindings/recipe_tests.py for each tested version of the `gamenetworkingsockets` recipe.
// Two connections that are a pair send each other a message over the loopback network, so that the
// messages are encrypted, sent as UDP packets and decrypted.

#import "Basic";
#import "String";
#import "Extensions/Bindings/GameNetworkingSockets";

main :: () {
    error: SteamNetworkingErrMsg;

    assert(GameNetworkingSockets_Init(null, *error), "%", to_string(error.data));
    defer GameNetworkingSockets_Kill();

    sockets := SteamAPI_SteamNetworkingSockets_v009();

    assert(sockets != null);

    first, second: HSteamNetConnection;

    assert(SteamAPI_ISteamNetworkingSockets_CreateSocketPair(sockets, *first, *second, true, null, null));
    defer SteamAPI_ISteamNetworkingSockets_CloseConnection(sockets, first, 0, null, false);
    defer SteamAPI_ISteamNetworkingSockets_CloseConnection(sockets, second, 0, null, false);

    send(sockets, first, "from the first");
    send(sockets, second, "from the second");
    expect(sockets, second, "from the first");
    expect(sockets, first, "from the second");

    print("ok\n");
}

send :: (sockets: *ISteamNetworkingSockets, connection: HSteamNetConnection, text: string) {
    result := SteamAPI_ISteamNetworkingSockets_SendMessageToConnection(sockets, connection, text.data,
        xx text.count, k_nSteamNetworkingSend_Reliable, null);

    assert(result == .k_EResultOK, "sending: %", result);
}

// Waits for the next message of `connection`, which must be `text`.
expect :: (sockets: *ISteamNetworkingSockets, connection: HSteamNetConnection, text: string) {
    for 1..500 {
        SteamAPI_ISteamNetworkingSockets_RunCallbacks(sockets);

        message: *SteamNetworkingMessage_t;
        count := SteamAPI_ISteamNetworkingSockets_ReceiveMessagesOnConnection(sockets, connection, *message, 1);

        assert(count >= 0, "the connection is not valid");

        if count == 1 {
            received := to_string(cast(*u8) message.m_pData, message.m_cbSize);

            assert(equal(received, text), "received %", received);
            SteamAPI_SteamNetworkingMessage_t_Release(message);
            return;
        }

        sleep_milliseconds(10);
    }

    assert(false, "no message within 5 seconds");
}
