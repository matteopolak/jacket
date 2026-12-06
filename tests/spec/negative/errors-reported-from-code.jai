#import "Basic";
#import "Compiler";

check_name :: (name: string) {
    if name == "forbidden" compiler_report("the name `forbidden` is not allowed here");
}

#run check_name("forbidden");

main :: () {}
