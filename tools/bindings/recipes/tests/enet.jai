// Run by tools/bindings/recipe_tests.py for each tested version of the `enet` recipe. It sends
// nothing: hosts with no address bind no port.

#import "Basic";
#import "Extensions/Bindings/ENet";

main :: () {
    version := enet_linked_version();

    print("version %.%.%\n", (version >> 16) & 0xff, (version >> 8) & 0xff, version & 0xff);
    assert(enet_initialize() == 0);
    defer enet_deinitialize();

    host := enet_host_create(null, 2, 1, 0, 0);

    assert(host != null);
    defer enet_host_destroy(host);
    assert(host.peerCount == 2);

    packet := enet_packet_create("hello".data, 5, cast(u32) ENetPacketFlag.ENET_PACKET_FLAG_RELIABLE);

    assert(packet != null && packet.dataLength == 5);
    enet_packet_destroy(packet);

    print("ok\n");
}
