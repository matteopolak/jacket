// A null descriptor set contains nothing, so FD_ISSET on it reads 0.

#import "Basic";
#import "Socket";

main :: () {
    print("calling FD_ISSET(0, null)\n");
    r := FD_ISSET(0, null); // must not dereference the null set

    print("FD_ISSET = %\n", r);
    assert(r == 0);
    print("ok\n");
}
