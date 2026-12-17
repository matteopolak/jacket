// test: only(.LINUX,.MACOS)
#import "Basic";
S :: #import "Socket";

main :: () {
    set: S.fd_set;
    capacity := cast(s32) (size_of(S.fd_set) * 8);

    assert(S.FD_ISSET(0, null) == 0);
    assert(S.FD_ISSET(-1, *set) == 0);
    assert(S.FD_ISSET(capacity, *set) == 0);
    S.FD_SET(capacity - 1, *set);
    assert(S.FD_ISSET(capacity - 1, *set) == 1);
    S.FD_CLR(capacity - 1, *set);
    assert(S.FD_ISSET(capacity - 1, *set) == 0);
    print("ok\n");
}

// Cites: [@dbechrd/dlb_001, enet/enet.jai:370], [@dirthutgames/emberborn-voxel, modules/enet/module.jai:1314]
//= stdout
//| ok
//= stderr
