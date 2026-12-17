// Every kind of type has a tag, so a switch over the tags can name each one, `SCOPE` included, which
// public code names though no value has it.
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

// A switch that names every tag is complete without any other member.
is_complete :: (info: *Type_Info) -> bool {
    if #complete info.type == {
        case .INTEGER; #through;
        case .FLOAT; #through;
        case .BOOL; #through;
        case .STRING; #through;
        case .POINTER; #through;
        case .PROCEDURE; #through;
        case .VOID; #through;
        case .STRUCT; #through;
        case .ARRAY; #through;
        case .OVERLOAD_SET; #through;
        case .ANY; #through;
        case .ENUM; #through;
        case .POLYMORPHIC_VARIABLE; #through;
        case .TYPE; #through;
        case .CODE; #through;
        case .UNTYPED_LITERAL; #through;
        case .UNTYPED_ENUM; #through;
        case .SCOPE; #through;
        case .VARIANT;
            return true;
    }
}

main :: () {
    print("%\n", is_complete(type_info(int)));
    print("%\n", name_of(type_info(int)));
    print("%\n", name_of(type_info(Type)));
    print("%\n", name_of(type_info(string)));
}

// Cites: [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:03:39]
//= stdout
//| true
//| number
//| compile-time
//| other
