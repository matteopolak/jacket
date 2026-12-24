// The peer protocol: each message is a length, a JSON header and then `size` bytes of content.

Request :: struct {
    command: string; // "scan", "read", "write", "remove"
    path: string;
    permissions: u32;
    modified: s64;
    size: s64;
}

Reply :: struct {
    ok: bool;
    size: s64;
}

MAX_HEADER :: 64 * 1024;
MAX_CONTENT :: 256 * 1024 * 1024;

send_message :: (stream: Io.Tcp_Stream, header: $T, content: [] u8 = .[]) -> bool {
    text := Json.to_json(header);

    defer free(text);
    length := cast(u32) text.count;
    _, error := Io.write(stream, .[cast(u8) length, cast(u8) (length >> 8), cast(u8) (length >> 16), cast(u8) (length >> 24)]);

    if error == .NONE _, error = Io.write(stream, text);
    if error == .NONE && content.count _, error = Io.write(stream, content);

    return error == .NONE;
}

read_exactly :: (stream: Io.Tcp_Stream, buffer: [] u8) -> bool {
    count, error := Io.read_full(stream, buffer);
    return error == .NONE && count == buffer.count;
}

receive_header :: (stream: Io.Tcp_Stream, $T: Type) -> T, bool {
    result: T;
    length: u32;

    if !read_exactly(stream, .{ 4, cast(*u8) *length }) return result, false;
    if length > MAX_HEADER return result, false;

    text := alloc_string(length);

    defer free(text);
    if !read_exactly(stream, cast([] u8) text) return result, false;

    parsed, error := Json.from_json(T, text);

    return parsed, error.kind == .NONE;
}

receive_content :: (stream: Io.Tcp_Stream, size: s64) -> [] u8, bool {
    if size < 0 || size > MAX_CONTENT return .[], false;

    data := NewArray(size, u8, false);
    if !read_exactly(stream, data) {
        array_free(data);
        return .[], false;
    }

    return data, true;
}

Remote_Peer :: struct {
    using #as peer: Peer;
    stream: Io.Tcp_Stream;
}

ask :: (remote: *Remote_Peer, request: Request, content: [] u8 = .[]) -> Reply, [] u8, bool {
    if !send_message(remote.stream, request, content) return .{}, .[], false;

    reply, received := receive_header(remote.stream, Reply);
    if !received return .{}, .[], false;

    data, complete := receive_content(remote.stream, reply.size);

    if !complete || !reply.ok {
        array_free(data);
        return reply, .[], false;
    }

    return reply, data, true;
}

remote_peer :: (stream: Io.Tcp_Stream, name: string) -> Remote_Peer {
    result: Remote_Peer;
    result.name = name;
    result.stream = stream;
    result.scan = (peer: *Peer, known: *Tree) -> Tree, bool {
        tree: Tree;
        _, data, ok := ask(cast(*Remote_Peer) peer, .{ command = "scan" });

        defer array_free(data);
        if !ok return tree, false;

        entries, error := Json.from_json([] Entry, cast(string) data);
        if error.kind != .NONE return tree, false;
        for entries Map.insert(*tree, it.path, it);

        array_free(entries);

        return tree, true;
    };

    result.read = (peer: *Peer, path: string) -> [] u8, bool {
        _, data, ok := ask(cast(*Remote_Peer) peer, .{ command = "read", path = path });
        return data, ok;
    };

    result.write = (peer: *Peer, entry: Entry, data: [] u8) -> bool {
        request := Request.{ "write", entry.path, entry.permissions, entry.modified, data.count };
        _, _, ok := ask(cast(*Remote_Peer) peer, request, data);
        return ok;
    };

    result.erase = (peer: *Peer, path: string) -> bool {
        _, _, ok := ask(cast(*Remote_Peer) peer, .{ command = "remove", path = path });
        return ok;
    };

    return result;
}

Server :: struct {
    root: string;
    known: Tree;
}

handle :: (server: *Server, stream: Io.Tcp_Stream) {
    while true {
        request, received := receive_header(stream, Request);
        if !received return;

        defer {
            free(request.command);
            free(request.path);
        }

        content, complete := receive_content(stream, request.size);
        if !complete return;

        defer array_free(content);

        // Hashing and file work block the thread, so one request is handled at a time anyway.
        reply: Reply;
        data: [] u8;

        if request.command == "scan" {
            tree, ok := scan(server.root, *server.known);
            if ok {
                entries: [..] Entry;

                defer array_free(entries);
                for tree array_add(*entries, it);

                text := Json.to_json(entries);

                data = cast([] u8) text;
                reply.ok = true;
                free_tree(*server.known);
                server.known = tree;
            }
        } else if request.command == "read" {
            if safe_path(request.path) {
                read, failure := F.read_all(F.join(server.root, request.path));
                data = read;
                reply.ok = !F.failed(failure);
            }
        } else if request.command == "write" {
            entry := Entry.{ path = request.path, permissions = request.permissions, modified = request.modified };
            reply.ok = store_file(server.root, entry, content);
        } else if request.command == "remove" {
            reply.ok = remove_file(server.root, request.path);
        }

        reply.size = data.count;
        sent := send_message(stream, reply, data);

        free(data.data);
        if !sent return;

        reset_temporary_storage();
    }
}

serve :: (root: string, address: string) -> bool {
    listener, error := Io.tcp_listen(address);
    if error != .NONE {
        log_error("Cannot listen on %: %", address, error);
        return false;
    }

    print("serving % on %\n", root, address);
    server: Server;
    server.root = root;
    Io.catch_interrupts();
    Io.spawn((listener: *Io.Tcp_Listener) {
        while !Io.interrupted() Io.sleep(100);
        Io.close(listener.*);
    }, *listener);

    while true {
        stream, accept_error := Io.accept(listener);
        if accept_error != .NONE break;

        Client :: struct {
            server: *Server;
            stream: Io.Tcp_Stream;
        }

        client := New(Client);
        client.* = .{ *server, stream };
        Io.spawn((client: *Client) {
            handle(client.server, client.stream);
            Io.close(client.stream);
            free(client);
        }, client);
    }

    free_tree(*server.known);

    return true;
}
