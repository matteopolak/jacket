// test: only(.MACOS)
// The `MTL*Make` functions of the headers fill the record they return.
#import "Basic";
#import "Metal";

main :: () {
    color := MTLClearColorMake(0.25, 0.5, 0.75, 1.0);

    print("color: % % % %\n", color.red, color.green, color.blue, color.alpha);

    origin := MTLOriginMake(1, 2, 3);
    size := MTLSizeMake(4, 5, 6);

    print("origin: % % %\n", origin.x, origin.y, origin.z);
    print("size: % % %\n", size.width, size.height, size.depth);

    region := MTLRegionMake2D(7, 8, 9, 10);

    print("region: % % % % % %\n", region.origin.x, region.origin.y, region.origin.z, region.size.width, region.size.height, region.size.depth);

    line := MTLRegionMake1D(11, 12);

    print("line: % % %\n", line.origin.x, line.size.width, line.size.height);

    position := MTLSamplePositionMake(0.5, 0.25);

    print("position: % %\n", position.x, position.y);
}

// Ours: Metal binding generated from the headers
//= stdout
//| color: 0.25 0.5 0.75 1
//| origin: 1 2 3
//| size: 4 5 6
//| region: 7 8 0 9 10 1
//| line: 11 12 1
//| position: 0.5 0.25
