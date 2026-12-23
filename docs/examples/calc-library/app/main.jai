#import "Basic";
#import "calc";

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    area, error := calculate("width * height", variables, .[]);

    if error print("%\n", error);
    else print("area = %\n", area);
}
