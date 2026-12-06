#import "Basic";

init :: (window: int) -> success: bool #must {
    return window > 0;
}

main :: () {
    init(1);
}
