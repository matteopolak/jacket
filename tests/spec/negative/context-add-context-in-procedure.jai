// The context is settled before any procedure is compiled, so `#add_context` belongs at file scope.
#import "Basic";

main :: () {
    #add_context late := 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#add_context is only allowed at file scope"
