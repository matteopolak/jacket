#import "Basic";

main :: () {
    enabled := true;
    flag: u32 = ifx enabled 1 else 0;

    print("%\n", flag);
}
