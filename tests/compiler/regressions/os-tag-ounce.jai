// `OUNCE` is the other name of `NN_SWITCH2`: same value, and `OS == .OUNCE` holds on that target only.
#import "Basic";

main :: () {
    #if OS == .OUNCE {
        assert(OS == .NN_SWITCH2);
    } else {
        assert(OS != .NN_SWITCH2);
    }

    assert(Operating_System_Tag.OUNCE == Operating_System_Tag.NN_SWITCH2);
    assert(cast(u32) Operating_System_Tag.OUNCE == 12);
    assert(Operating_System_Tag.OUNCE != Operating_System_Tag.NN_SWITCH);
    print("ok\n");
}
// Ours: jaic's OS tag names for its Switch target
