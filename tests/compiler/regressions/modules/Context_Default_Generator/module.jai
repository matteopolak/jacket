#import "Basic";
#import,file "../Context_Default_Shared/module.jai";

VALUE :: #run value();

value :: () -> int {
    return 3;
}

// VALUE runs compile-time code before the call needs the signature of copy_text.
generate :: () -> string {
    return copy_text(tprint("from_module :: () -> int { return %; }", VALUE));
}

#insert #run generate();
