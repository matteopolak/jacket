#import "Basic";
#import "Extensions/Json";

User :: struct {
    name: string;
    languages: [..] string;
}

main :: () {
    text := #string JSON
{"name": "Ada", "languages": ["Jai", "C"]}
JSON;
    user, error := from_json(User, text);
    assert(error.kind == .NONE, "%", error.message);
    defer free(*user, Json_Decoded);

    print("% writes %\n", user.name, user.languages);
    print("%\n", to_json(User.{ name = "Grace" }));
}
