#module_parameters(LOUD := false);

#import "Basic";

hello :: (name: string) {
    #if LOUD print("HELLO, %!\n", name);
    else print("hello, %\n", name);
}

plain :: () {
    print("plain\n");
}
