#import "Basic";

run_code :: (code: Code) #expand {
    secret := 100;
    #insert code;
}

main :: () {
    run_code(#code print("%\n", secret));
}
