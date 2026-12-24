// Run by tools/bindings/recipe_tests.py for each tested version of the `evdev` recipe.
// Describes a mouse with the system's libevdev, without a device.

#import "Basic";
#import "Extensions/Bindings/Evdev";

main :: () {
    device := libevdev_new();

    assert(device != null);
    libevdev_set_name(device, "Test mouse");

    relative := cast,no_check(u32) libevdev_event_type_from_name("EV_REL");
    x := cast,no_check(u32) libevdev_event_code_from_name(relative, "REL_X");
    y := cast,no_check(u32) libevdev_event_code_from_name(relative, "REL_Y");

    assert(libevdev_enable_event_code(device, relative, x, null) == 0);
    assert(libevdev_has_event_code(device, relative, x) == 1);
    assert(libevdev_has_event_code(device, relative, y) == 0);
    assert(to_string(libevdev_get_name(device)) == "Test mouse");
    libevdev_free(device);
    print("ok\n");
}
