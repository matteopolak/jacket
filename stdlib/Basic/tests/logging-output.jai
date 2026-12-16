#import "Basic";

main :: () {
    log("out %", 7);
    log_error("err %", true);
}

//= stdout
//| out 7
//= stderr
//| err true
