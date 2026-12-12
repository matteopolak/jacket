#import "Basic";

Holder :: struct {
    context_copy: #Context;
}

main :: () {
    holder: Holder;
    print("%\n", size_of(#Context) == size_of(type_of(holder.context_copy)));
}
