#import "Basic";
Win :: #import "Windows";
#import "Compiler";

#run {
    // Noon UTC on 1 June 2026 at three hours east of it.
    utc, local, back: Win.SYSTEMTIME;
    utc.wYear = 2026;
    utc.wMonth = 6;
    utc.wDay = 1;
    utc.wHour = 12;
    root := compiler_get_nodes(#code 1);

    assert(Win.SystemTimeToTzSpecificLocalTimeEx(null, *utc, *local) != 0);
    assert(local.wHour == 15, "local hour %", local.wHour);
    assert(Win.TzSpecificLocalTimeToSystemTimeEx(null, *local, *back) != 0);
    assert(back.wHour == 12, "UTC hour %", back.wHour);
}

main :: () {}
