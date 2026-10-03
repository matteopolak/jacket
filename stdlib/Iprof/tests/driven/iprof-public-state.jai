#import "Basic";
I :: #import "Iprof"(USE_GRAPHICS = false);
Alias :: #import "Iprof"(USE_GRAPHICS = false);
Other :: #import "Iprof"(USE_GRAPHICS = false, DO_HISTORY = false);

main :: () {
    location: I.GraphLocation;

    assert(type_of(location.x0) == float && type_of(location.sy) == float);
    assert(!I.update_cursor && I.zone_infos.count == 0);
    array_resize(*I.zone_infos, 1);
    I.zone_infos[0].name = "original public state zone";
    assert(Alias.zone_infos.count == 1 && Alias.zone_infos[0].name == I.zone_infos[0].name);
    assert(Other.zone_infos.count == 0);
    array_free(I.zone_infos);
    print("ok\n");
}
