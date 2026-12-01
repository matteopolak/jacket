// to_calendar handles dates before 1970.

#import "Basic";

main :: () {
    ct := to_calendar(APOLLO_TIME_FOR_JAN_1_1970 - seconds_to_apollo(86400)); // one day before the Unix epoch: 1969-12-31

    print("year=% (want 1969) month0=% (want 11) day0=% (want 30)\n", ct.year, ct.month_starting_at_0, ct.day_of_month_starting_at_0);
    assert(ct.year == 1969);
    assert(ct.month_starting_at_0 == 11);
    assert(ct.day_of_month_starting_at_0 == 30);
    print("ok\n");
}
