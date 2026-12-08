// `IS_ELSEWHERE` names the same flag as `ELSEWHERE`, as `IS_C_CALL` does `C_CALL`.
#import "Basic";

inside :: () {}

main :: () {
    here := cast(*Type_Info_Procedure) type_info(type_of(inside));

    assert(Procedure_Flags.IS_ELSEWHERE == .ELSEWHERE);
    assert(!(here.procedure_flags & .IS_ELSEWHERE));
    print("ok\n");
}
