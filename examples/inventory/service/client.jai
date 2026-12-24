// The client: one channel to the server, and a procedure for each thing the command line does.

Client :: struct {
    config: Tls.Tls_Config;
    channel: Grpc.Channel;
    roots: string;
}

open_client :: (client: *Client, url: string, certificate: string) -> bool {
    roots, failure := F.read_text(certificate);
    if F.failed(failure) {
        log_error("%", F.describe(failure));
        return false;
    }

    client.roots = roots;
    client.config.roots_pem = roots;
    client.config.alpn = string.["h2"];
    error := Tls.tls_config_init(*client.config);
    if error.kind != .NONE {
        log_error("%", Tls.error_text(error));
        return false;
    }

    client.channel.transport.base_url = url;
    client.channel.transport.tls = *client.config;

    return true;
}

close_client :: (client: *Client) {
    Grpc.close_channel(*client.channel);
    Tls.tls_config_free(*client.config);
    free(client.roots);
}

report :: (status: Grpc.Status) -> bool {
    if status.code == .OK return true;
    print("error %: %\n", status.code, status.message);
    return false;
}

do_put :: (client: *Client, sku: string, quantity: s32, price: float64) -> bool {
    item: Api.inv.Item;
    item.sku = sku;
    item.quantity = quantity;
    item.price = price;
    _, status := Service.Put_call(*client.channel, item);

    defer Grpc.free_status(*status);

    return report(status);
}

do_get :: (client: *Client, sku: string) -> bool {
    item, status := Service.Get_call(*client.channel, .{ sku = sku });

    defer Proto.free_protobuf(*item);
    defer Grpc.free_status(*status);
    if !report(status) return false;

    print("% x % at %\n", item.sku, item.quantity, item.price);

    return true;
}

do_watch :: (client: *Client, prefix: string, limit: s32) -> bool {
    call, opened := Service.Watch_open(*client.channel);
    if opened.code != .OK return report(opened);

    defer Service.Watch_Client.close(*call);
    Service.Watch_Client.send(*call, .{ prefix = prefix, limit = limit });
    Service.Watch_Client.close_send(*call);

    while true {
        event, kind := Service.Watch_Client.receive(*call);
        if kind != .MESSAGE break;
        defer Proto.free_protobuf(*event);
        print("% % % %\n", event.sequence, event.kind, event.item.sku, event.item.quantity);
    }

    status := Service.Watch_Client.finish(*call);

    defer Grpc.free_status(*status);

    return report(status);
}

do_import :: (client: *Client, count: s32) -> bool {
    call, opened := Service.Import_open(*client.channel);
    if opened.code != .OK return report(opened);

    defer Service.Import_Client.close(*call);

    for 1..count {
        item: Api.inv.Item;
        item.sku = tprint("bulk-%", it);
        item.quantity = xx (it % 7);
        item.price = 0.5;
        if it % 10 == 0 item.quantity = -1;

        status := Service.Import_Client.send(*call, item);
        if status.code != .OK break;
    }

    Service.Import_Client.close_send(*call);
    summary, kind := Service.Import_Client.receive(*call);
    if kind == .MESSAGE {
        print("imported %, rejected %, worth %\n", summary.received, summary.rejected, summary.value);
        Proto.free_protobuf(*summary);
    }

    status := Service.Import_Client.finish(*call);

    defer Grpc.free_status(*status);

    return report(status);
}

// Sends each delta and waits for the level it gives.
do_adjust :: (client: *Client, sku: string, deltas: [] s32) -> bool {
    call, opened := Service.Adjusting_open(*client.channel);
    if opened.code != .OK return report(opened);

    defer Service.Adjusting_Client.close(*call);

    for deltas {
        status := Service.Adjusting_Client.send(*call, .{ sku = sku, delta = it });
        if status.code != .OK break;

        level, kind := Service.Adjusting_Client.receive(*call);
        if kind != .MESSAGE break;

        print("% -> % %\n", it, level.quantity, level.error);
        Proto.free_protobuf(*level);
    }

    Service.Adjusting_Client.close_send(*call);
    status := Service.Adjusting_Client.finish(*call);

    defer Grpc.free_status(*status);

    return report(status);
}

// Many unary calls from several fibers over one channel.
do_load :: (client: *Client, count: s32) -> bool {
    Job :: struct {
        client: *Client;
        first: s32;
        count: s32;
        failed: *int;
        done: *Io.Wait_Group;
    }

    FIBERS :: 16;
    failed := 0;
    done: Io.Wait_Group;

    Io.add(*done, FIBERS);
    jobs: [FIBERS] Job;
    for *jobs {
        it.* = .{ client, cast(s32) it_index * count, count, *failed, *done };
        Io.spawn((job: *Job) {
            defer Io.done(job.done);

            for 1..job.count {
                sku := tprint("load-%", (job.first + it) % 50);
                if !do_put(job.client, sku, 1, 2.0) job.failed.* += 1;
                if !do_get_quiet(job.client, sku) job.failed.* += 1;
                reset_temporary_storage();
            }
        }, it);
    }

    Io.wait(*done);
    print("% calls, % failed\n", cast(int) count * FIBERS * 2, failed);

    return failed == 0;
}

do_get_quiet :: (client: *Client, sku: string) -> bool {
    item, status := Service.Get_call(*client.channel, .{ sku = sku });
    defer Proto.free_protobuf(*item);
    defer Grpc.free_status(*status);
    return status.code == .OK;
}
