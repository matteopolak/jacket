// Code chunks cannot be joined: a bare operator is not a code value.
#import "Basic";

apply :: (op: Code) #expand {
    value := 1 #insert op 2;
}

main :: () {
    apply(#code +);
    print("done\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `#insert`"
