#scope_file
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Gltf";

// A float accessor whose middle element is a sparse replacement, and a normalized byte pair beside a padded MAT2.
SPARSE :: "{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":8,\"uri\":\"data:application/octet-stream;base64,AQAAAACAAEA=\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":1},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4}],\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"SCALAR\",\"sparse\":{\"count\":1,\"indices\":{\"bufferView\":0,\"componentType\":5121},\"values\":{\"bufferView\":1}}}]}";
NUMERIC :: "{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,gH8A/wECAAMEBQAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":2},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":6}],\"accessors\":[{\"bufferView\":0,\"componentType\":5120,\"normalized\":true,\"count\":2,\"type\":\"SCALAR\"},{\"bufferView\":1,\"componentType\":5121,\"count\":1,\"type\":\"MAT2\"}]}";

#scope_export
unpack_whole_accessors :: () {
    asset, error := gltf_load(NUMERIC);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    bytes, e0 := gltf_unpack_floats(*asset, 0);

    require(e0.kind == .NONE);
    defer free(bytes.data);
    require_equal(bytes.count, 2);
    expect(bytes[0] == -1 && bytes[1] == 1);

    matrix, e1 := gltf_unpack_floats(*asset, 1);

    require(e1.kind == .NONE);
    defer free(matrix.data);
    require_equal(matrix.count, 4);
    expect(matrix[0] == 1 && matrix[1] == 2 && matrix[2] == 4 && matrix[3] == 5);

    _, bad := gltf_unpack_floats(*asset, 9);

    expect_equal(bad.kind, Gltf_Error_Kind.INVALID);
    gltf_error_free(*bad);
} @test

unpack_applies_sparse_replacement :: () {
    asset, error := gltf_load(SPARSE);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    values, e := gltf_unpack_floats(*asset, 0);

    require(e.kind == .NONE);
    defer free(values.data);
    require_equal(values.count, 3);
    expect(values[0] == 0 && values[1] == 2.0078125 && values[2] == 0);
} @test

unpack_vectors_and_matrices :: () {
    asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AACAPwAAAEAAAEBAAACAQAAAoEAAAMBAAADgQAAAAEEAABBBAAAgQQ==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":40}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"},{\"bufferView\":0,\"componentType\":5126,\"count\":5,\"type\":\"VEC2\"},{\"bufferView\":0,\"componentType\":5126,\"count\":10,\"type\":\"SCALAR\"}]}");

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    positions, e0 := gltf_unpack_vectors(*asset, 0, Vec3);

    require(e0.kind == .NONE);
    defer free(positions.data);
    require_equal(positions.count, 3);
    expect(positions[0] == Vec3.{ 1, 2, 3 } && positions[2] == Vec3.{ 7, 8, 9 });

    uvs, e1 := gltf_unpack_vectors(*asset, 1, Vec2);

    require(e1.kind == .NONE);
    defer free(uvs.data);
    require_equal(uvs.count, 5);
    expect(uvs[4] == Vec2.{ 9, 10 });

    // The wrong width or kind of accessor is refused, and so is an index out of range.
    _, wrong_width := gltf_unpack_vectors(*asset, 0, Vec4);

    expect_equal(wrong_width.kind, Gltf_Error_Kind.INVALID);
    gltf_error_free(*wrong_width);

    _, scalar := gltf_unpack_vectors(*asset, 2, Vec2);

    expect_equal(scalar.kind, Gltf_Error_Kind.INVALID);
    gltf_error_free(*scalar);

    _, missing := gltf_unpack_vectors(*asset, 9, Vec3);

    expect_equal(missing.kind, Gltf_Error_Kind.INVALID);
    gltf_error_free(*missing);

    _, not_a_matrix := gltf_unpack_matrices(*asset, 0, Mat3);

    expect_equal(not_a_matrix.kind, Gltf_Error_Kind.INVALID);
    gltf_error_free(*not_a_matrix);
} @test

// A MAT2 of bytes has two padding bytes after each column; they are not part of the matrix.
unpack_matrices_remove_column_padding :: () {
    asset, error := gltf_load(NUMERIC);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    matrices, e := gltf_unpack_matrices(*asset, 1, Mat2);

    require(e.kind == .NONE);
    defer free(matrices.data);
    require_equal(matrices.count, 1);
    expect(matrices[0].cols[0] == Vec2.{ 1, 2 } && matrices[0].cols[1] == Vec2.{ 4, 5 });
} @test
