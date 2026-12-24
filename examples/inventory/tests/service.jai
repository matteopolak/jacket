// The service over a real TLS connection on this machine.

#import "Basic";
#import "Extensions/Testing";
Io :: #import "Extensions/Io";
Tls :: #import "Extensions/Tls";
Http :: #import "Extensions/Http";
Grpc :: #import "Extensions/Grpc";
Proto :: #import "Extensions/Protobuf";
F :: #import "Extensions/File";
Map :: #import "Extensions/Hash_Map";
#import,dir "../service";

CERT :: "certs/cert.pem";
KEY :: "certs/key.pem";

// A server on a port of its own and a client that trusts its certificate.
with_service :: (body: (client: *Client, state: *State)) {
    Run :: struct {
        body: (client: *Client, state: *State);
    }

    run := Run.{ body };

    Io.io_run((run: *Run) {
        certificate, _ := F.read_text(CERT);
        key, _ := F.read_text(KEY);

        defer free(certificate);
        defer free(key);
        tls: Tls.Tls_Config;
        tls.certificate_chain_pem = certificate;
        tls.private_key_pem = key;
        tls.alpn = string.["h2"];
        require(Tls.tls_config_init(*tls).kind == .NONE);
        defer Tls.tls_config_free(*tls);

        state: State;

        defer release_state(*state);
        handlers: Service.Handlers;
        app: Http.App;

        defer Http.free(*app);
        app.config.tls = *tls;
        app.config.address = "127.0.0.1:0";
        register_service(*app, *handlers, *state);
        server, failed := Http.start(*app);

        require(failed.kind == .NONE, "%: %", failed.kind, failed.message);
        defer Http.close(*server);

        client: Client;

        require(open_client(*client, copy_string(Http.server_url(server),, temp), CERT));
        defer close_client(*client);
        run.body(*client, *state);
    }, *run);
}

an_item_comes_back :: () {
    with_service((client: *Client, state: *State) {
        _, status := Service.Put_call(*client.channel, .{ sku = "a", quantity = 3 });

        expect_equal(status.code, Grpc.Status_Code.OK);
        Grpc.free_status(*status);
        item, got := Service.Get_call(*client.channel, .{ sku = "a" });

        expect_equal(item.quantity, 3);
        Proto.free_protobuf(*item);
        Grpc.free_status(*got);
    });
} @test

a_missing_item_is_not_found :: () {
    with_service((client: *Client, state: *State) {
        item, status := Service.Get_call(*client.channel, .{ sku = "zz" });
        expect_equal(status.code, Grpc.Status_Code.NOT_FOUND);
        Proto.free_protobuf(*item);
        Grpc.free_status(*status);
    });
} @test

import_counts_the_bad_ones :: () {
    with_service((client: *Client, state: *State) {
        expect(do_import(client, 30));
        expect_equal(state.items.count, 27);
    });
} @test

a_watcher_hears_a_change :: () {
    with_service((client: *Client, state: *State) {
        call, opened := Service.Watch_open(*client.channel);

        require(opened.code == .OK);
        defer Service.Watch_Client.close(*call);
        Service.Watch_Client.send(*call, .{ prefix = "a", limit = 1 });
        Service.Watch_Client.close_send(*call);

        // The server has the watch once its fiber has run.
        while !state.watchers.count Io.sleep(1);

        expect(do_put(client, "banana", 1, 1));
        expect(do_put(client, "apple", 2, 1));

        event, kind := Service.Watch_Client.receive(*call);

        require(kind == .MESSAGE);
        defer Proto.free_protobuf(*event);
        expect_equal(event.item.sku, "apple");
        expect_equal(event.sequence, 2);
    });
} @test

stock_does_not_go_below_zero :: () {
    with_service((client: *Client, state: *State) {
        expect(do_put(client, "nut", 3, 1));
        expect(do_adjust(client, "nut", .[-2, -2]));
        item := Map.get(*state.items, "nut");

        require(item != null);
        expect_equal(item.quantity, 1);
    });
} @test
