#import "Basic";
#import "System";

check :: () -> bool {
    logical := get_number_of_processors();
    cores := get_number_of_processors(.ALL_PHYSICAL);

    assert(logical > 0 && cores > 0 && cores <= logical, "% processors, % cores", logical, cores);
    print("processors ok %\n", OS);

    return true;
}

#run check();
main :: () {}
