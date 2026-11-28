program_result :: () -> int { x:=3; body::#code { x += 2; }; { x:=100; #insert body; } return x; }
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
