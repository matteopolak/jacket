// `json_read_signed` holds a number to both of its bounds.
#import "Basic";
#import "Extensions/Json";
#import "Extensions/Testing";

both_bounds :: () {
    read :: (text: string, low: s64, high: s64) -> bool {
        r: Json_Reader;
        n: s64;

        json_reader_init(*r, text);
        defer json_reader_free(*r);

        return json_read_signed(*r, *n, low, high, "small number");
    }

    expect(read("5", 5, 20));
    expect(!read("5", 10, 20));
    expect(!read("21", 10, 20));
    expect(read("-20", -20, -10));
    expect(!read("-5", -20, -10));
    expect(!read("-21", -20, -10));
} @test
