// The lobby as an HTTP service (`Extensions/Http` server, JSON bodies) and the client calls for it. Native only: the
// browser build reaches a lobby with `fetch` and the same routes.
//
//   GET    /sessions?map=NAME        list live sessions                    -> [Session_Info]
//   POST   /sessions                 register {name, host, map, max_players} -> 201 Session_Info
//   POST   /sessions/{id}/heartbeat  {players}                             -> 204 (404 when unknown)
//   POST   /sessions/{id}/join       take a seat                           -> Session_Info (409 when full)
//   POST   /sessions/{id}/leave      give a seat back                      -> 204
//   DELETE /sessions/{id}            unregister                            -> 204
//
// ```jai,no_run
// service: Lobby_Service;
// app: Http.App;
// lobby_routes(*app, *service);
// Http.serve(*app);
// ```

// What a lobby server needs besides the registry.
Lobby_Service :: struct {
    lobby: Lobby;
    // Simulated clock for tests; 0 uses the wall clock.
    clock_ms: s64;
}

// Body of a registration.
Lobby_Registration :: struct {
    name: string;
    host: string;
    map: string = "default";
    max_players: s32 = 16;
}

// Body of a heartbeat.
Lobby_Heartbeat :: struct {
    players: s32 = -1;
}

// Adds the lobby routes to `app` and makes `service` its state.
lobby_routes :: (app: *Http.App, service: *Lobby_Service) {
    app.state = service;
    Http.get(app, "/sessions", lobby_http_list);
    Http.post(app, "/sessions", lobby_http_register);
    Http.post(app, "/sessions/{id}/heartbeat", lobby_http_heartbeat);
    Http.post(app, "/sessions/{id}/join", lobby_http_join);
    Http.post(app, "/sessions/{id}/leave", lobby_http_leave);
    Http.delete(app, "/sessions/{id}", lobby_http_remove);
}

// Registers a session with the service at `base_url`; the returned info (owned by the caller; `lobby_info_free`)
// has the id for later heartbeats.
lobby_client_register :: (client: *Http.Client, base_url: string,
                          registration: Lobby_Registration) -> Session_Info, bool {
    response, error := Http.post(client, tprint("%/sessions", base_url), registration);

    defer Http.close(*response);
    if error.kind != .NONE || response.status != 201 return .{}, false;

    info, decode_error := Http.read_json(*response, Session_Info);

    return info, decode_error.kind == .NONE;
}

// The live sessions (optionally on one map). The array and its strings are owned by the caller (`lobby_list_free`).
lobby_client_list :: (client: *Http.Client, base_url: string, map := "") -> [] Session_Info, bool {
    url := ifx map.count then tprint("%/sessions?map=%", base_url, map) else tprint("%/sessions", base_url);
    response, error := Http.get(client, url);

    defer Http.close(*response);
    if error.kind != .NONE || response.status != 200 return .[], false;

    list, decode_error := Http.read_json(*response, [] Session_Info);

    return list, decode_error.kind == .NONE;
}

// Tells the service the session is still alive and how many players it has.
lobby_client_heartbeat :: (client: *Http.Client, base_url: string, id: string, players: s32) -> bool {
    url := tprint("%/sessions/%/heartbeat", base_url, id);
    response, error := Http.post(client, url, Lobby_Heartbeat.{ players = players });
    defer Http.close(*response);
    return error.kind == .NONE && response.status == 204;
}

// Takes a seat in a session and returns where to connect. False when it is gone or full.
lobby_client_join :: (client: *Http.Client, base_url: string, id: string) -> Session_Info, bool {
    response, error := Http.post(client, tprint("%/sessions/%/join", base_url, id));

    defer Http.close(*response);
    if error.kind != .NONE || response.status != 200 return .{}, false;

    info, decode_error := Http.read_json(*response, Session_Info);

    return info, decode_error.kind == .NONE;
}

// Removes the session from the service.
lobby_client_remove :: (client: *Http.Client, base_url: string, id: string) -> bool {
    response, error := Http.delete(client, tprint("%/sessions/%", base_url, id));
    defer Http.close(*response);
    return error.kind == .NONE && response.status == 204;
}

// Frees what `lobby_client_register` and `lobby_client_join` returned.
lobby_info_free :: (info: *Session_Info) {
    Json.free_json(info);
}

// Frees what `lobby_client_list` returned.
lobby_list_free :: (list: *[] Session_Info) {
    Json.free_json(list);
}

#scope_file

Http :: #import "Extensions/Http";
Json :: #import "Extensions/Json";

service_now :: (service: *Lobby_Service) -> s64 {
    return ifx service.clock_ms > 0 then service.clock_ms else lobby_now_ms();
}

lobby_http_list :: (request: *Http.Request, service: *Http.State(Lobby_Service)) -> [] Session_Info {
    map, _ := Http.query_param(request, "map");
    return lobby_list(*service.lobby, map, service_now(service));
}

lobby_http_register :: (body: Http.Json(Lobby_Registration),
                        service: *Http.State(Lobby_Service)) -> Http.Response, Http.Http_Error {
    registration := body.temporary;
    if registration.name.count == 0 return .{}, Http.bad_request("name must not be empty");
    if registration.max_players <= 0 return .{}, Http.bad_request("max_players must be positive");

    id := lobby_create(*service.lobby, registration.name, registration.host, registration.map,
                       registration.max_players, service_now(service));
    info := lobby_find(*service.lobby, id);

    return Http.created(info.*, tprint("/sessions/%", id)), .{};
}

lobby_http_heartbeat :: (id: Http.Path("id", string), body: Http.Json(Lobby_Heartbeat),
                         service: *Http.State(Lobby_Service)) -> Http.Http_Error {
    known := lobby_heartbeat(*service.lobby, id.value, body.temporary.players, service_now(service));
    if !known return Http.not_found("no session %", id.value);
    return .{};
}

lobby_http_join :: (id: Http.Path("id", string), service: *Http.State(Lobby_Service)) -> Session_Info, Http.Http_Error {
    info := lobby_find(*service.lobby, id.value);
    if !info return .{}, Http.not_found("no session %", id.value);

    joined, ok := lobby_join(*service.lobby, id.value, service_now(service));
    if !ok return .{}, Http.conflict("session % is full", id.value);

    return joined, .{};
}

lobby_http_leave :: (id: Http.Path("id", string), service: *Http.State(Lobby_Service)) -> Http.Http_Error {
    if !lobby_find(*service.lobby, id.value) return Http.not_found("no session %", id.value);
    lobby_leave(*service.lobby, id.value);
    return .{};
}

lobby_http_remove :: (id: Http.Path("id", string), service: *Http.State(Lobby_Service)) -> Http.Http_Error {
    if !lobby_remove(*service.lobby, id.value) return Http.not_found("no session %", id.value);
    return .{};
}
