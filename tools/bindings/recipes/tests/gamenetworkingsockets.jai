// Run by tools/bindings/recipe_tests.py for each tested version of the `gamenetworkingsockets` recipe.

#import "Basic";
#import "Extensions/Bindings/GameNetworkingSockets";
#import "String";

main :: () {
    error: SteamNetworkingErrMsg;

    assert(GameNetworkingSockets_Init(null, *error), "%", to_string(error.data));
    defer GameNetworkingSockets_Kill();

    sockets := SteamAPI_SteamNetworkingSockets_v009();

    // Two connections to each other over the loopback device, so the message is encrypted and sent.
    client, server: HSteamNetConnection;

    assert(SteamAPI_ISteamNetworkingSockets_CreateSocketPair(sockets, *client, *server, true, null, null));

    defer {
        SteamAPI_ISteamNetworkingSockets_CloseConnection(sockets, client, 0, null, false);
        SteamAPI_ISteamNetworkingSockets_CloseConnection(sockets, server, 0, null, false);
    }

    text := "hello over loopback";
    sent := SteamAPI_ISteamNetworkingSockets_SendMessageToConnection(sockets, client, text.data, cast(u32) text.count, k_nSteamNetworkingSend_Reliable, null);

    assert(sent == .k_EResultOK, "%", sent);

    message: *SteamNetworkingMessage_t;

    for 1..500 {
        SteamAPI_ISteamNetworkingSockets_RunCallbacks(sockets);

        if SteamAPI_ISteamNetworkingSockets_ReceiveMessagesOnConnection(sockets, server, *message, 1) == 1 break;

        sleep_milliseconds(10);
    }

    assert(message != null, "no message arrived");
    defer SteamAPI_SteamNetworkingMessage_t_Release(message);

    received: string;

    received.data = message.m_pData;
    received.count = message.m_cbSize;
    assert(received == text, "%", received);
    assert(message.m_conn == server);
    print("ok\n");
}
