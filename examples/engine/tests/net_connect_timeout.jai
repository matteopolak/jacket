#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

a_client_that_gets_no_answer_gives_up_and_can_be_freed :: (t: *Test) {
    rig := net_rig(5, .{}, .{ timeout = 1 });

    defer net_rig_free(rig);

    client := net_rig_client(rig, .{ timeout = 1 });

    // The server never hears from it: the cable is cut before the first packet.
    loopback_kill(*client.transport);
    net_rig_run(rig, 60 * 3);

    assert(client.net.state == .DISCONNECTED, "client state %", client.net.state);
    assert(client.net.reject_reason == "no answer from the server", "reason %", client.net.reject_reason);
} @test
