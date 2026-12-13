// A braced struct literal given to an overload set binds to a struct parameter before a `Code`
// parameter, which would only run it as code.
#import "Basic";

Style :: struct {
    width: s64;
    height: s64;
}

element :: (style := Style.{}, key := "", body := #code {}) -> s64 #expand {
    #insert body;
    return style.width;
}

element :: (body: Code) -> s64 #expand {
    return element(Style.{}, "", body);
}

element :: (style: Style, body: Code) -> s64 #expand {
    return element(style, "", body);
}

ran: s64;

main :: () {
    assert(element({ width = 3, height = 4 }) == 3);
    assert(element({ width = 5 }, #code {
        ran += 1;
    }) == 5);
    assert(ran == 1);
    element(#code {
        ran += 10;
    });
    assert(ran == 11);
}
