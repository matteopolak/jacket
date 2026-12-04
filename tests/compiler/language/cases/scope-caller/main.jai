#import "Basic";

Add_Values :: (c1 := #scope_caller) #expand {
    value := 19;
    Sum(c1);
}

Sum :: (c1: Scope, c2 := #scope_caller) #expand {
    result := c1.value + c2.value;
    print("Result is %\n", result);
}

main :: () {
    value := 23;
    Add_Values();
}
