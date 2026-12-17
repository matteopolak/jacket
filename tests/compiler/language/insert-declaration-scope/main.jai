#import "Basic";

Record :: struct {
    value: int;
}

verify :: () -> bool {
    seed_code :: #code seed := 2;
    alias_code :: #code Alias :: Record;
    object_code :: #code using object := Record.{ value = 4 };

    forward_code :: #code forward :: (amount: int = 3) -> int {
        return amount + 1;
    }

    callback_code :: #code callback := forward;

    #insert seed_code;
    #insert alias_code;
    #insert object_code;
    #insert forward_code;
    #insert callback_code;
    value = 9;
    #assert Alias == Record;
    if seed != 2 || object.value != 9 || callback() != 4 || callback(amount = 5) != 6 return false;

    source := 7;
    captured :: #code result := source;

    {
        // jailint: allow(shadowed_local): this regression checks declaration shadowing and scope.
        source := 11;
        #insert captured;
        if result != 7 return false;
    }

    {
        // jailint: allow(shadowed_local): this regression checks declaration shadowing and scope.
        source := 11;
        #insert,scope() captured;
        if result != 11 return false;
    }

    sum := 0;

    nested :: #code {
        {
            hidden := 17;
        }

        local := 3;

        defer sum += local;
        sum = 1;
    }

    #insert nested;

    return sum == 4;
}

program_result :: () -> s32 {
    if !verify() return 1;
    print("ok\n");
    return 0;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
// Cites: [@jblow-stream-2021-03-21-lets-essaying-prepare-expand-more-private, 0:21:30], [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:01:31]
