// Compile-time code that a type waits for (its size, a default, an enum's value, a `#modify`)
// can read the type table. The table has the finished types and leaves out the one that waits.
#import "Basic";
#import "Compiler";

listed :: (name: string) -> int {
    found := 0;

    for get_type_table() {
        if it.type == .STRUCT && (cast(*Type_Info_Struct) it).name == name found += 1;
        if it.type == .ENUM && (cast(*Type_Info_Enum) it).name == name found += 1;
    }

    return found;
}

Plain :: struct {
    later: *Holder;
}

Sized :: struct {
    data: [#run 3 * listed("Plain") + 100 * listed("Sized")] u8;
}

Holder :: struct {
    inner: Sized;
    after: int;
}

Defaulted :: struct {
    x: int = #run listed("Plain") + 100 * listed("Defaulted");
    y := 5;
}

Other_Default :: struct {
    x: int = #run listed("Plain") + 100 * listed("Other_Default");
}

Valued :: enum {
    ONE :: 1;
    TWO :: #run 2 * listed("Plain") + 100 * listed("Valued");
}

Checked :: struct(T: Type) #modify {
    return listed("Plain") == 1;
} {
    value: T;
}

size_from_modify :: (x: $T) -> int #modify {
    return listed("Plain") == 1;
} {
    return size_of(T);
}

By_Modify :: struct {
    data: [#run size_from_modify(cast(u16) 1)] u8;
}

main :: () {
    // The run is nested in the lowering of this procedure.
    Local :: struct {
        data: [#run 4 * listed("Plain") + 100 * listed("Local")] u8;
    }

    holder: Holder;
    defaulted: Defaulted;
    other: Other_Default;
    checked: Checked(s16);

    print("% % %\n", holder.inner.data.count, size_of(Holder), size_of(Local));
    print("% % %\n", defaulted.x, defaulted.y, other.x);
    print("% % %\n", Valued.TWO, cast(int) Valued.TWO, size_of(type_of(checked)));
    print("% %\n", size_of(By_Modify), size_from_modify(1));

    // Each type is in the table once it is finished.
    print("% % %", #run listed("Sized"), #run listed("Defaulted"), #run listed("Other_Default"));
    print(" % % %\n", #run listed("Valued"), #run listed("Checked"), #run listed("By_Modify"));
}

// Ours: jaic's native output
//= stdout
//| 3 16 4
//| 1 5 1
//| TWO 2 2
//| 2 8
//| 1 1 1 1 1 1
