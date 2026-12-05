// Converts colors between red, green, blue and hue, saturation, value.
//
// ```jai
// #import "Math";
// assert(hsv_to_rgb(xyz(120, 1, 1)) == xyz(0, 1, 0));
// assert(rgb_to_hsv(xyz(1, 0, 0)) == xyz(0, 1, 1));
// ```

#scope_file
#load "color.jai";
#import "Basic";
#import "Math";
