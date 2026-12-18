// Math the engine adds on top of `Extensions/Linear`: transforms, batched culling and overlap tests,
// and trigonometry that gives the same bits natively, in the interpreter and in wasm.
//
// Vectors, quaternions and matrices are Linear's `Vec2`, `Vec3`, `Vec4`, `Quat`, `Mat3` and `Mat4`;
// import `Extensions/Linear` beside this module. Boxes, rays and frustums are `Extensions/Geometry`'s
// `Aabb3`, `Ray3` and `Frustum`. Every procedure here uses only `+ - * /`, `sqrt` and
// comparisons, which IEEE 754 rounds the same way everywhere, so physics and replicated state stay
// bit-identical across targets. Linear's `sin`, `cos` and the rotations built from angles
// (`from_axis_angle`, `from_euler`, `rotation_y`) call the platform's libm, which may differ in the
// last bit; use `dsin`, `dcos`, `datan2`, `dacos`, `quat_axis_angle` and `quat_euler` from here in
// anything that must be deterministic.
//
// ```jai
// #import "Extensions/Linear";
// #import,dir "../Engine_Math";
//
// t := Transform.{ position = Vec3.{ 1, 2, 3 } };
// p := transform_point(t, Vec3.ZERO);
// assert(p == Vec3.{ 1, 2, 3 });
// ```

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
SIMD :: #import "Extensions/SIMD";

#load "scalar.jai";
#load "transform.jai";
#load "batch.jai";
