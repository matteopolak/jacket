// A switch marked #complete must handle every member of its enum.
#import "Basic";

Hue :: enum {
    RED;
    GREEN;
    BLUE;
}

main :: () {
    hue := Hue.RED;
    if #complete hue == {
        case .RED; print("red\n");
        case .GREEN; print("green\n");
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#complete switch on Hue has no case for .BLUE"
