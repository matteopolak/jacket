// Helpers shared by the grid and the BVH.

#scope_module

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
Math :: #import "Math";
Hash_Map :: #import "Extensions/Hash_Map";

for_expansion :: Hash_Map.for_expansion;

shape_parameters_valid :: (kind: string, N: int, T: Type) -> bool, string {
    if N != 2 && N != 3 return false, tprint("Spatial: a % is 2- or 3-dimensional, not %", kind, N);
    if (cast(*Type_Info) T).type != .FLOAT return false, tprint("Spatial: % elements are float32 or float64, not %", kind, T);
    return true, "";
}

smin :: inline (a: $T, b: T) -> T {
    return ifx b < a then b else a;
}

smax :: inline (a: $T, b: T) -> T {
    return ifx b > a then b else a;
}

infinity :: ($T: Type) -> T {
    #if T == float32 return Math.FLOAT32_INFINITY;
    else return Math.FLOAT64_INFINITY;
}
