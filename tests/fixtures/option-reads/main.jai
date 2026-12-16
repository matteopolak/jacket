#import "Checked";

main :: () {
    values := int.[1, 2, 3];
    x := pick(values, 1);
    if x == 0 then return;
}
