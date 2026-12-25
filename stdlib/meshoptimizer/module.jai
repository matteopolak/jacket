// Bindings to meshoptimizer, a library that prepares triangle meshes for rendering.
//
// `meshopt_generateVertexRemap` merges duplicate vertices, `meshopt_optimizeVertexCache` reorders indices,
// `meshopt_simplify` reduces the triangle count, and `meshopt_encodeVertexBuffer` compresses vertex data.

// The declarations are the recipe's; `jacket dep add meshoptimizer@<version>` changes their version.
using Declarations :: #import "Extensions/Bindings/MeshOptimizer";
