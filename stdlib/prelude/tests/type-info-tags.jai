// Every kind of type has a tag, so a switch over the tags can name each one.
#import "Basic";

name_of :: (info: *Type_Info) -> string {
    if info.type == {
        case .INTEGER; #through;
        case .FLOAT; #through;
        case .BOOL;
            return "number";
        case .PROCEDURE; #through;
        case .OVERLOAD_SET; #through;
        case .POLYMORPHIC_VARIABLE; #through;
        case .TYPE; #through;
        case .CODE; #through;
        case .UNTYPED_LITERAL; #through;
        case .UNTYPED_ENUM; #through;
        case .SCOPE;
            return "compile-time";
        case;
            return "other";
    }
}

main :: () {
    print("%\n", name_of(type_info(int)));
    print("%\n", name_of(type_info(Type)));
    print("%\n", name_of(type_info(string)));
}
