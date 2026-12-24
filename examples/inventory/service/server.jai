// The server: items in memory, events to whoever watches.
//
// One thread runs every fiber, and no method waits between reading the store and changing it, so
// the store needs no lock. A server with more threads would.

Watcher :: struct {
    prefix: string;
    events: *Io.Channel([] u8); // encoded Event messages
}

State :: struct {
    items: Map.Map(string, *Api.inv.Item);
    watchers: [..] *Watcher;
    sequence: u64;
}

// A copy of `item` that the store owns. A request's strings and maps are freed with the request, and
// a round trip through the wire format copies all of them.
keep_item :: (item: Api.inv.Item) -> *Api.inv.Item {
    copy := New(Api.inv.Item);
    bytes, encoding := Proto.encode(item);

    defer free(bytes.data);
    assert(encoding.kind == .NONE);
    decoded, decoding := Proto.decode(Api.inv.Item, bytes);

    assert(decoding.kind == .NONE);
    copy.* = decoded;

    return copy;
}

publish :: (state: *State, kind: Api.inv.Kind, item: *Api.inv.Item) {
    state.sequence += 1;
    for watcher: state.watchers {
        if !begins_with(item.sku, watcher.prefix) continue;

        event := Api.inv.Event.{ kind = kind, item = item, sequence = state.sequence };
        bytes, error := Proto.encode(event);

        assert(error.kind == .NONE);
        // A watcher that cannot keep up loses events rather than stalling every writer.
        if !Io.try_send(watcher.events, bytes) free(bytes.data);
    }
}

store_item :: (state: *State, item: Api.inv.Item) -> string {
    if !item.sku return "sku is empty";
    if item.quantity < 0 return "quantity is negative";

    kind := Api.inv.Kind.CREATED;
    slot := Map.find(*state.items, item.sku);

    if !slot {
        Map.insert(*state.items, copy_string(item.sku), keep_item(item));
    } else {
        kind = .CHANGED;
        Proto.free_protobuf(slot.*);
        free(slot.*);
        slot.* = keep_item(item);
    }

    publish(state, kind, *item);

    return "";
}

put :: (call: *Service.Put_Server, data: *void) -> Grpc.Status {
    state := cast(*State) data;
    request, kind := Service.Put_Server.receive(call);

    if kind != .MESSAGE return .{ code = .INVALID_ARGUMENT, message = "no item" };

    defer Proto.free_protobuf(*request);
    problem := store_item(state, request);
    if problem return .{ code = .INVALID_ARGUMENT, message = problem };

    return Service.Put_Server.send(call, .{});
}

get :: (call: *Service.Get_Server, data: *void) -> Grpc.Status {
    state := cast(*State) data;
    request, kind := Service.Get_Server.receive(call);

    if kind != .MESSAGE return .{ code = .INVALID_ARGUMENT, message = "no key" };

    defer Proto.free_protobuf(*request);
    item := Map.get(*state.items, request.sku);
    if !item return .{ code = .NOT_FOUND, message = tprint("no item `%`", request.sku) };

    return Service.Get_Server.send(call, item.*);
}

watch :: (call: *Service.Watch_Server, data: *void) -> Grpc.Status {
    state := cast(*State) data;
    request, kind := Service.Watch_Server.receive(call);

    if kind != .MESSAGE return .{ code = .INVALID_ARGUMENT, message = "no request" };

    defer Proto.free_protobuf(*request);

    watcher := New(Watcher);

    defer free(watcher);
    watcher.prefix = request.prefix;
    watcher.events = Io.make_channel([] u8, 64);
    // One thread runs every fiber and nothing here waits, so the list needs no lock: a lock
    // would not be taken in a cancelled fiber anyway.
    array_add(*state.watchers, watcher);

    defer {
        array_unordered_remove_by_value(*state.watchers, watcher);
        Io.close(watcher.events);

        while true {
            left, got := Io.try_recv(watcher.events);
            if !got break;
            free(left.data);
        }

        Io.free(watcher.events);
    }

    sent := 0;
    while request.limit == 0 || sent < request.limit {
        bytes, error := Io.recv(watcher.events);
        if error != .NONE break;

        event, decoding := Proto.decode(Api.inv.Event, bytes);

        assert(decoding.kind == .NONE);
        free(bytes.data);
        status := Service.Watch_Server.send(call, event);

        Proto.free_protobuf(*event);
        if status.code != .OK return status;

        sent += 1;
    }

    return .{};
}

import_items :: (call: *Service.Import_Server, data: *void) -> Grpc.Status {
    state := cast(*State) data;
    summary: Api.inv.Summary;

    while true {
        item, kind := Service.Import_Server.receive(call);
        if kind == .ERROR return .{ code = .INTERNAL, message = "receiving failed" };
        if kind == .END break;

        defer Proto.free_protobuf(*item);

        if store_item(state, item) {
            summary.rejected += 1;
        } else {
            summary.received += 1;
            summary.value += item.price * item.quantity;
        }
    }

    return Service.Import_Server.send(call, summary);
}

adjust :: (call: *Service.Adjusting_Server, data: *void) -> Grpc.Status {
    state := cast(*State) data;

    while true {
        request, kind := Service.Adjusting_Server.receive(call);
        if kind == .ERROR return .{ code = .INTERNAL, message = "receiving failed" };
        if kind == .END return .{};

        defer Proto.free_protobuf(*request);

        level: Api.inv.Level;
        level.sku = request.sku;

        {
            item := Map.get(*state.items, request.sku);
            if !item {
                level.error = "unknown item";
            } else if item.quantity + request.delta < 0 {
                level.error = "not enough stock";
                level.quantity = item.quantity;
            } else {
                item.quantity += request.delta;
                level.quantity = item.quantity;
                publish(state, .CHANGED, item);
            }
        }

        status := Service.Adjusting_Server.send(call, level);
        if status.code != .OK return status;
    }

    return .{};
}

register_service :: (app: *Http.App, handlers: *Service.Handlers, state: *State) {
    handlers.state = state;
    handlers.Put = put;
    handlers.Get = get;
    handlers.Watch = watch;
    handlers.Import = import_items;
    handlers.Adjusting = adjust;
    Service.register(app, handlers);
}

// Serves until Ctrl+C. The certificate and key are PEM files.
serve :: (address: string, certificate_file: string, key_file: string) -> bool {
    certificate, failure := F.read_text(certificate_file);

    defer free(certificate);
    key, key_failure := F.read_text(key_file);

    defer free(key);

    if F.failed(failure) || F.failed(key_failure) {
        log_error("%", F.describe(ifx F.failed(failure) then failure else key_failure));
        return false;
    }

    tls: Tls.Tls_Config;
    tls.certificate_chain_pem = certificate;
    tls.private_key_pem = key;
    tls.alpn = string.["h2"]; // gRPC is HTTP/2
    error := Tls.tls_config_init(*tls);
    if error.kind != .NONE {
        log_error("%", Tls.error_text(error));
        return false;
    }

    defer Tls.tls_config_free(*tls);

    state: State;

    defer release_state(*state);
    handlers: Service.Handlers;
    app: Http.App;

    defer Http.free(*app);
    app.config.tls = *tls;
    app.config.address = address;
    app.config.threads = 1;
    register_service(*app, *handlers, *state);

    result := Http.serve(*app);
    if result.kind != .NONE log_error("%", result.message);

    return result.kind == .NONE;
}

release_state :: (state: *State) {
    for item, key: state.items {
        Proto.free_protobuf(item);
        free(item);
        free(key);
    }

    Map.free(*state.items);
    array_free(state.watchers);
}
