#import "Basic";

greeting :: (name: string) -> string {
    return sprint("hello, %", name);
}

main :: () {
    if greeting("ada").count > 3 print("long\n");
}
