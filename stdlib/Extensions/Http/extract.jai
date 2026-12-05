// Extractors: handler parameters that say what part of the request they want. The route
// registration (app.jai) reads the handler's parameter types at compile time, checks them
// against the route template and generates the code that fills them in, so a handler is just a
// function:
//
// ```jai,ignore
// get_user :: (id: Path("id", int), search: Query(Search), request: *Request) -> User, Http_Error { ... }
// ```
//
// Each extractor is a polymorphic struct with the decoded value in a member. `Path`, `Rest`,
// `Header` and `Header_Optional` name it `value`. The ones that decode a whole `T` (`Params`,
// `Query`, `Json`, `Form`) name it `temporary`, because that is what it is: the `T` is built in
// the temporary allocator, so strings and arrays in it are gone once the response is written.
// `body.temporary.name` reads that way on purpose; `copy_string` what has to outlive the request.

// One `{name}` of the route, parsed as a `T`: integers, floats, bools, strings and enums (by
// member name). A value that does not parse is a 400 that names the parameter.
//
// ```jai,skip_on(wasm)
// find_user :: (id: Path("id", int)) -> string {
//     return tprint("user %", id.value);
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     get(*app, "/users/{id}", find_user);
//
//     api := test_client(*app);
//
//     found, _ := get(api, "/users/7");
//     defer close(*found);
//
//     text, _ := read_text(*found);
//     defer free(text);
//     assert(text == "user 7");
//
//     invalid, _ := get(api, "/users/seven"); // not an int: 400
//     defer close(*invalid);
//     assert(invalid.status == 400);
// }
// ```
Path :: struct(NAME: string, T: Type) {
    value: T;
}

// Several `{params}` at once: every field of `T` names a parameter of the route. The `T` lives in
// temporary storage for the request.
//
// ```jai,skip_on(wasm)
// Post_Key :: struct {
//     user: int;
//     post: string;
// }
//
// get_post :: (key: Params(Post_Key)) -> string {
//     return tprint("% / %", key.temporary.user, key.temporary.post);
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     get(*app, "/users/{user}/posts/{post}", get_post);
//
//     api := test_client(*app);
//     response, _ := get(api, "/users/7/posts/intro");
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(text == "7 / intro");
// }
// ```
Params :: struct(T: Type) {
    temporary: T;
}

// The `{name...}` tail of the route as one string (the rest of the path, percent-decoded).
//
// ```jai,skip_on(wasm)
// file :: (path: Rest("path")) -> string {
//     return path.value;
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     get(*app, "/files/{path...}", file);
//
//     api := test_client(*app);
//     response, _ := get(api, "/files/css/site.css");
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(text == "css/site.css");
// }
// ```
Rest :: struct(NAME: string) {
    value: string;
}

// The query string, decoded into a `T` with the rules and notes of JSON (`default`, `rename`,
// `alias`...): a field without `default` is required, repeated keys fill arrays. The `T` lives in
// temporary storage for the request.
//
// ```jai,skip_on(wasm)
// Search :: struct {
//     term: string;
//     page: int; @json(default)
// }
//
// search :: (query: Query(Search)) -> string {
//     return tprint("% on page %", query.temporary.term, query.temporary.page);
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     get(*app, "/search", search);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/search?term=ada&page=2");
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//     assert(text == "ada on page 2");
//
//     missing, _ := get(api, "/search"); // `term` is required: 400
//     defer close(*missing);
//     assert(missing.status == 400);
// }
// ```
Query :: struct(T: Type) {
    temporary: T;
}

// The whole request body as JSON, read before the handler runs (`read_json` does the same from a
// `*Body`). `Content-Type: application/json` is required (415 otherwise), a body that is not
// valid JSON is a 400 and one of the wrong shape a 422; both name the JSON path. A body over the
// route's `max_body` is a 413. The `T` lives in temporary storage for the request: copy the
// strings you keep.
//
// ```jai,skip_on(wasm)
// New_User :: struct {
//     name: string;
// }
//
// User :: struct {
//     id: int;
//     name: string;
// }
//
// create :: (body: Json(New_User)) -> User {
//     return .{ id = 1, name = copy_string(body.temporary.name) };
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     post(*app, "/users", create);
//
//     api := test_client(*app);
//     response, _ := post(api, "/users", New_User.{ name = "ada" });
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(response.status == 200 && text.count > 0);
// }
// ```
Json :: struct(T: Type) {
    temporary: T;
}

// An `application/x-www-form-urlencoded` body, read before the handler runs and decoded like a
// query string. The same limit and the same lifetime as `Json`.
//
// ```jai,skip_on(wasm)
// Signup :: struct {
//     name: string;
//     age: int;
// }
//
// signup :: (form: Form(Signup)) -> string {
//     return tprint("% is %", form.temporary.name, form.temporary.age);
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     post(*app, "/signup", signup);
//
//     api := test_client(*app);
//     request := Client_Request.{
//         method = .POST,
//         url = "/signup",
//         headers = Header_Field.[.{ name = "Content-Type", value = "application/x-www-form-urlencoded" }],
//         body = bytes_of("name=Ada&age=36"),
//     };
//
//     response, _ := send(api, request);
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//
//     assert(text == "Ada is 36");
// }
// ```
Form :: struct(T: Type) {
    temporary: T;
}

// One request header, parsed as a `T`. A missing header is a 400; `Header_Optional` allows it.
//
// ```jai,skip_on(wasm)
// count :: (count: Header("X-Count", int)) -> string {
//     return tprint("%", count.value + 1);
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     get(*app, "/next", count);
//
//     api := test_client(*app);
//
//     response, _ := send(api, .{ method = .GET, url = "/next", headers = Header_Field.[.{ name = "X-Count", value = "41" }] });
//     defer close(*response);
//
//     text, _ := read_text(*response);
//     defer free(text);
//     assert(text == "42");
//
//     missing, _ := get(api, "/next"); // a missing header is a 400
//     defer close(*missing);
//     assert(missing.status == 400);
// }
// ```
Header :: struct(NAME: string, T: Type) {
    value: T;
}

// One request header that may be missing, parsed as a `T` when it is there. `present` says which; when it is false `value` is
// the zero value. A header that is present but does not parse as `T` is still a 400. Strings point into the request and
// last as long as it does.
//
// ```jai,skip_on(wasm)
// trace :: (trace: Header_Optional("X-Trace", string)) -> string {
//     return ifx trace.present then trace.value else "none";
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     get(*app, "/trace", trace);
//
//     api := test_client(*app);
//
//     without, _ := get(api, "/trace");
//     defer close(*without);
//
//     text, _ := read_text(*without);
//     defer free(text);
//     assert(text == "none");
//
//     with, _ := send(api, .{ method = .GET, url = "/trace", headers = Header_Field.[.{ name = "X-Trace", value = "abc" }] });
//     defer close(*with);
//
//     text2, _ := read_text(*with);
//     defer free(text2);
//     assert(text2 == "abc");
// }
// ```
Header_Optional :: struct(NAME: string, T: Type) {
    value: T;
    present: bool;
}

// The shared state set with `app.state = *my_state`. Take it as `*State(My_State)`; the fields
// of `My_State` are reachable directly. The pointer is the state itself, not a copy: handlers on
// several threads see the same memory, so guard what they change.
//
// ```jai,skip_on(wasm)
// Counter :: struct {
//     hits: int;
// }
//
// bump :: (counter: *State(Counter)) -> string {
//     counter.hits += 1; // the fields of the state are reachable directly
//     return tprint("%", counter.hits);
// }
//
// main :: () {
//     app: App;
//     defer free_app(*app);
//
//     counter: Counter;
//     app.state = *counter;
//     get(*app, "/bump", bump);
//
//     api := test_client(*app);
//
//     first, _ := get(api, "/bump");
//     close(*first);
//     second, _ := get(api, "/bump");
//     close(*second);
//
//     assert(counter.hits == 2);
// }
// ```
State :: struct(T: Type) {
    using value: T;
}

#scope_module

// Run time: one procedure per extractor. The generated thunk of a route calls them.
extract_path :: (request: *Request, position: int, name: string, $T: Type) -> T, Http_Error {
    text := frame_of(request).params[position].value;

    #if T == string {
        return text, .{};
    } else {
        value, failure := from_param(T, text,, temp);

        if failure.kind != .NONE {
            return .{}, input_error(400, "path", name, tprint("invalid path parameter `%`: %", name, failure.message));
        }

        return value, .{};
    }
}

extract_params :: (request: *Request, $T: Type) -> T, Http_Error {
    value, failure := from_query(T, frame_of(request).params,, temp);

    if failure.kind != .NONE {
        return .{}, input_error(400, "path", failure.path, tprint("invalid path parameter%: %", ifx failure.path.count then tprint(" `%`", failure.path) else "", failure.message));
    }

    return value, .{};
}

extract_query :: (request: *Request, $T: Type) -> T, Http_Error {
    pairs := query_pairs(request);

    value, failure := from_query(T, pairs,, temp);

    if failure.kind != .NONE {
        return .{}, input_error(400, "query", failure.path, bad_pairs_detail("query parameter", failure, pairs));
    }

    return value, .{};
}

extract_form :: (request: *Request, body: *Body, $T: Type) -> T, Http_Error {
    content_type, found := header(request, "Content-Type");

    if !found || !media_type_is(content_type, "application/x-www-form-urlencoded") {
        return .{}, input_error(415, "body", "", ifx found then tprint("expected a form body (Content-Type: application/x-www-form-urlencoded), got `%`", content_type) else "expected a form body (Content-Type: application/x-www-form-urlencoded), but there was no Content-Type header");
    }

    bytes, error := read_all(body);

    if error.kind != .NONE return .{}, error;

    pairs := parse_query(string.{ bytes.count, bytes.data },, temp);

    value, failure := from_query(T, pairs,, temp);

    if failure.kind != .NONE {
        return .{}, input_error(400, "form", failure.path, bad_pairs_detail("form field", failure, pairs));
    }

    return value, .{};
}

extract_header :: (request: *Request, name: string, $T: Type) -> T, Http_Error {
    text, found := header(request, name);

    if !found {
        return .{}, input_error(400, "header", name, tprint("missing required header `%`", name));
    }

    #if T == string {
        return text, .{};
    } else {
        value, failure := from_param(T, text,, temp);

        if failure.kind != .NONE {
            return .{}, input_error(400, "header", name, tprint("invalid header `%`: %", name, failure.message));
        }

        return value, .{};
    }
}

extract_header_optional :: (request: *Request, name: string, $T: Type) -> T, bool, Http_Error {
    text, found := header(request, name);

    if !found return .{}, false, .{};

    value, error := extract_header(request, name, T);

    return value, true, error;
}

// What went wrong in a query or form: the field, the problem and the text that was given.
bad_pairs_detail :: (what: string, failure: Json_Error, pairs: [] Pair) -> string {
    if failure.path.count == 0 return failure.message;

    for pairs {
        if it.key == failure.path {
            return tprint("% `%`: % (got `%`)", what, failure.path, failure.message, it.value);
        }
    }

    return tprint("% `%`: %", what, failure.path, failure.message);
}

// The value a handler returned, as a response

respond :: (request: *Request, value: Response) -> Response {
    return value;
}

respond :: (request: *Request, value: string) -> Response {
    return text(value);
}

respond :: (request: *Request, value: [] u8) -> Response {
    return bytes_response(value, "application/octet-stream");
}

// A handler whose only result is an error: no error is 204.
respond :: (request: *Request, value: Http_Error) -> Response {
    if value.kind != .NONE return error_response(request, value);

    return status_only(204);
}

// Anything else is JSON with status 200 (`created(value)` for a 201).
respond :: (request: *Request, value: $T) -> Response {
    return json(value);
}

// Compile time: what a route registration checks and generates

Param_Kind :: enum u8 {
    UNKNOWN;
    PATH;
    PARAMS;
    REST;
    QUERY;
    JSON;
    HEADER;
    HEADER_OPTIONAL;
    FORM;
    BODY;
    REQUEST;
    STATE;
}

classify :: (info: *Type_Info) -> Param_Kind {
    if info.type == .STRUCT {
        name := (cast(*Type_Info_Struct) info).name;

        if name == "Path" return .PATH;
        if name == "Params" return .PARAMS;
        if name == "Rest" return .REST;
        if name == "Query" return .QUERY;
        if name == "Json" return .JSON;
        if name == "Header" return .HEADER;
        if name == "Header_Optional" return .HEADER_OPTIONAL;
        if name == "Form" return .FORM;
    }

    if info.type == .POINTER {
        pointee := (cast(*Type_Info_Pointer) info).pointer_to;

        if pointee.type == .STRUCT {
            name := (cast(*Type_Info_Struct) pointee).name;

            if name == "Request" return .REQUEST;
            if name == "Body" return .BODY;
            if name == "State" return .STATE;
        }
    }

    return .UNKNOWN;
}

is_body_kind :: (kind: Param_Kind) -> bool {
    return kind == .JSON || kind == .FORM || kind == .BODY;
}

// The type of the `index`th parameter of the procedure type `H`.
arg_type :: (H: Type, index: int) -> Type {
    info := cast(*Type_Info_Procedure) H;

    return cast(Type) info.argument_types[index];
}

// The T of an extractor that holds a struct in its `value` member.
value_info :: (info: *Type_Info) -> *Type_Info {
    for (cast(*Type_Info_Struct) info).members {
        if it.name == "value" || it.name == "temporary" return it.type;
    }

    return null;
}

route_name :: (method: Method, template: string) -> string {
    return tprint("%s %s", method_name(method), template);
}

// A problem with a route, reported at the line that registered it.
report :: (loc: Source_Code_Location, method: Method, template: string, message: string) {
    compiler_report(loc.fully_pathed_filename, loc.line_number, loc.character_number, tprint("Http: route `% %`: %", method_name(method), template, message));
}

// A template that cannot be parsed.
check_template :: (template: string, method: Method, loc: Source_Code_Location) {
    parsed := parse_template(template);
    defer array_reset(*parsed.segments);

    if parsed.error.count report(loc, method, template, parsed.error);
}

describe_names :: (names: [] string) -> string {
    if names.count == 0 return "the route has no parameters";

    builder: String_Builder;

    append(*builder, "the route has ");

    for names {
        if it_index > 0 append(*builder, ", ");

        print(*builder, "`{%}`", it);
    }

    return builder_to_string(*builder,, temp);
}

// The position of the `{name}` among the route's parameters.
param_position :: (template: string, name: string) -> int {
    parsed := parse_template(template);

    defer array_reset(*parsed.segments);
    position := 0;

    for parsed.segments {
        if it.kind == .STATIC continue;

        if it.text == name return position;

        position += 1;
    }

    return -1;
}

check_param :: (template: string, method: Method, loc: Source_Code_Location, extractor: string, name: string, rest: bool) {
    parsed := parse_template(template);

    defer array_reset(*parsed.segments);

    if parsed.error.count return;

    names := template_names(parsed);

    defer array_reset(*names);

    for parsed.segments {
        if it.kind == .STATIC || it.text != name continue;

        if rest && it.kind != .REST {
            report(loc, method, template, tprint("the handler asks for %(\"%\"), which needs the rest of the path, but `{%}` takes one segment; write `{%...}` in the route", extractor, name, name, name));
        }

        return;
    }

    if extractor == "Params" {
        report(loc, method, template, tprint("the Params struct has a field `%`, but the route has no `{%}` parameter (%)", name, name, describe_names(names)));

        return;
    }

    report(loc, method, template, tprint("the handler asks for %(\"%\", ...), but the route has no `{%}` parameter (%)", extractor, name, name, describe_names(names)));
}

// A parameter type that text can be parsed into.
check_scalar :: (info: *Type_Info, template: string, method: Method, loc: Source_Code_Location, what: string) {
    ok := info.type == .INTEGER || info.type == .FLOAT || info.type == .BOOL || info.type == .STRING || info.type == .ENUM;

    if !ok {
        report(loc, method, template, tprint("%: that type cannot be parsed from text; use an integer, float, bool, string or enum", what));
    }
}

report_parameter :: (loc: Source_Code_Location, method: Method, template: string, index: int, type_name: string) {
    report(loc, method, template, tprint("handler parameter % has type `%`, which is not an extractor. Use Path(\"name\", T), Params(T), Rest(\"name\"), Query(T), Json(T), Form(T), Header(\"name\", T), Header_Optional(\"name\", T), *Body, *Request or *State(T)", index + 1, type_name));
}

report_bodies :: (loc: Source_Code_Location, method: Method, template: string) {
    report(loc, method, template, "the handler has more than one body extractor (Json, Form, *Body), but a request has one body");
}

report_returns :: (loc: Source_Code_Location, method: Method, template: string, message: string) {
    report(loc, method, template, message);
}

// The checks and constants a route needs, as source text for `#insert` in `add_route`.
generate_prelude :: (H: Type) -> string {
    info := cast(*Type_Info_Procedure) H;
    out: String_Builder;

    print(*out, "#run check_template(FULL, METHOD, LOC);\n");

    bodies := 0;

    for argument, index: info.argument_types {
        kind := classify(argument);

        print(*out, "A% :: #run arg_type(H, %);\n", index, index);

        if kind == {
            case .PATH;
                print(*out, "#run check_param(FULL, METHOD, LOC, \"Path\", A%.NAME, false);\n", index);
                print(*out, "#run check_scalar(type_info(A%.T), FULL, METHOD, LOC, tprint(\"Path(\\\"%\\\", ...)\", A%.NAME));\n", index, "%", index);
                print(*out, "PI% :: #run param_position(FULL, A%.NAME);\n", index, index);
            case .HEADER;
                print(*out, "#run check_scalar(type_info(A%.T), FULL, METHOD, LOC, tprint(\"Header(\\\"%\\\", ...)\", A%.NAME));\n", index, "%", index);
            case .HEADER_OPTIONAL;
                print(*out, "#run check_scalar(type_info(A%.T), FULL, METHOD, LOC, tprint(\"Header_Optional(\\\"%\\\", ...)\", A%.NAME));\n", index, "%", index);
            case .REST;
                print(*out, "#run check_param(FULL, METHOD, LOC, \"Rest\", A%.NAME, true);\n", index);
                print(*out, "PI% :: #run param_position(FULL, A%.NAME);\n", index, index);
            case .PARAMS;
                fields := value_info(argument);

                if fields && fields.type == .STRUCT {
                    for (cast(*Type_Info_Struct) fields).members {
                        if it.flags & .CONSTANT continue;

                        print(*out, "#run check_param(FULL, METHOD, LOC, \"Params\", \"%\", false);\n", it.name);
                    }
                }
            case .UNKNOWN;
                print(*out, "#run report_parameter(LOC, METHOD, FULL, %, \"%\");\n", index, tprint("%", cast(Type) argument));
            case; // Other members deliberately do nothing.
        }

        if is_body_kind(kind) bodies += 1;
    }

    if bodies > 1 print(*out, "#run report_bodies(LOC, METHOD, FULL);\n");

    count := info.return_types.count;

    if count > 2 {
        print(*out, "#run report_returns(LOC, METHOD, FULL, \"the handler returns % values; return a value and an optional Http_Error\");\n", count);
    } else if count == 2 && info.return_types[1] != type_info(Http_Error) {
        print(*out, "#run report_returns(LOC, METHOD, FULL, \"the second value a handler returns must be an Http_Error\");\n");
    }

    return builder_to_string(*out,, temp);
}

// The body of a route's thunk: fills in the arguments, calls the handler and turns the result
// into a response.
generate_call :: (H: Type) -> string {
    info := cast(*Type_Info_Procedure) H;
    out: String_Builder;
    arguments: String_Builder;

    for argument, index: info.argument_types {
        kind := classify(argument);

        if index > 0 append(*arguments, ", ");

        if kind == {
            case .PATH;
                print(*out, "a%: A%;\n{ value, error := extract_path(request, PI%, A%.NAME, A%.T); if error.kind != .NONE return error_response(request, error); a%.value = value; }\n", index, index, index, index, index, index);
                print(*arguments, "a%", index);
            case .PARAMS;
                print(*out, "a%: A%;\n{ value, error := extract_params(request, A%.T); if error.kind != .NONE return error_response(request, error); a%.temporary = value; }\n", index, index, index, index);
                print(*arguments, "a%", index);
            case .REST;
                print(*out, "a%: A%;\na%.value = frame_of(request).params[PI%].value;\n", index, index, index, index);
                print(*arguments, "a%", index);
            case .QUERY;
                print(*out, "a%: A%;\n{ value, error := extract_query(request, A%.T); if error.kind != .NONE return error_response(request, error); a%.temporary = value; }\n", index, index, index, index);
                print(*arguments, "a%", index);
            case .JSON;
                print(*out, "a%: A%;\n{ value, error := read_json(body_of(request), A%.T); if error.kind != .NONE return error_response(request, error); a%.temporary = value; }\n", index, index, index, index);
                print(*arguments, "a%", index);
            case .FORM;
                print(*out, "a%: A%;\n{ value, error := extract_form(request, body_of(request), A%.T); if error.kind != .NONE return error_response(request, error); a%.temporary = value; }\n", index, index, index, index);
                print(*arguments, "a%", index);
            case .HEADER;
                print(*out, "a%: A%;\n{ value, error := extract_header(request, A%.NAME, A%.T); if error.kind != .NONE return error_response(request, error); a%.value = value; }\n", index, index, index, index, index);
                print(*arguments, "a%", index);
            case .HEADER_OPTIONAL;
                print(*out, "a%: A%;\n{ value, present, error := extract_header_optional(request, A%.NAME, A%.T); if error.kind != .NONE return error_response(request, error); a%.value = value; a%.present = present; }\n", index, index, index, index, index, index);
                print(*arguments, "a%", index);
            case .BODY;
                print(*arguments, "body_of(request)");
            case .REQUEST;
                print(*arguments, "request");
            case .STATE;
                print(*out, "if !frame_of(request).app.state return error_response(request, internal_error(\"this route takes a State, but app.state was never set\"));\n");
                print(*out, "s%: A% = cast(A%) frame_of(request).app.state;\n", index, index, index);
                print(*arguments, "s%", index);
            case;
                // Reported by the prelude; keep the generated code well formed.
                print(*arguments, "{}");
        }
    }

    call := builder_to_string(*arguments,, temp);

    count := info.return_types.count;

    if count == 0 {
        print(*out, "handler(%);\nreturn status_only(204);\n", call);
    } else if count == 1 {
        print(*out, "r0 := handler(%);\nreturn respond(request, r0);\n", call);
    } else {
        print(*out, "r0, r1 := handler(%);\nif r1.kind != .NONE return error_response(request, r1);\nreturn respond(request, r0);\n", call);
    }

    return builder_to_string(*out,, temp);
}
