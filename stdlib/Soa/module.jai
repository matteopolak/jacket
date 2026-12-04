// Fixed-size arrays of structs stored as one array per member: `Soa(T, N)`.
//
// ```jai
// Point :: struct {
//     x: float;
//     y: float;
// }
// points: Soa(Point, 4);
// points[0] = .{ 1, 2 };
// assert(points.y[0] == 2);
// ```

#load "soa.jai";

#scope_file
