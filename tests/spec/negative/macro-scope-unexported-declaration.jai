#import "Basic";

declare_value :: () #expand {
    hidden_value := 31;
}

main :: () {
    declare_value();
    print("%\n", hidden_value);
}
