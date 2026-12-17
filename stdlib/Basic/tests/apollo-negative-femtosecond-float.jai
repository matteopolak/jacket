// to_float64_seconds of an Apollo_Time one femtosecond before zero is -1e-15, not zero.
#import "Basic";

main :: () {
    // Exactly -1 femtosecond in the reviewed signed128 representation.
    input := Apollo_Time.{ 0xffffffffffffffff, -1 };
    seconds, valid := to_float64_seconds(input);

    if !valid exit(2);

    if seconds == 0 {
        write_string("negative femtosecond converted to zero\n");
        exit(3);
    }

    if seconds != -1.0e-15 exit(4);
}

// Cites: [@ivo-balbaert/the_way_to_jai, examples/06/6B/6B.2_measuring_time.jai:18], [@arjenwitteveen/jai-midi, midi.jai:13]
//= stdout
