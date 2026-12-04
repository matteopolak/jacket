#import "Basic";

// `#scope_bind` binds declarations visible where it is written.
expose :: (body: Code, caller := #scope_caller) #expand {
    #scope_bind(caller)(missing);
    #insert body;
}

main :: () {
    expose(#code {
        print("hi\n");
    });
}
