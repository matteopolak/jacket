// Saving, loading and hashing: baked meshes can be stored and loaded without baking again, and
// meshes and crowds hash to one number so that tests and replays can compare them.

NAV_MAGIC :: 0x5641_4E31; // "1NAV"
NAV_FORMAT :: 1;

// Saves a mesh into `out` (cleared first): its settings, tiles and off-mesh links. The polygon
// links and lookup grid are made again on load.
//
// ```jai
// bytes: [..] u8;
// save_navmesh(mesh, *bytes);
// loaded := load_navmesh(bytes);
// assert(loaded != null && navmesh_hash(loaded) == navmesh_hash(mesh));
// ```
save_navmesh :: (mesh: *Nav_Mesh, out: *[..] u8) {
    out.count = 0;
    put_value(out, cast(u32) NAV_MAGIC);
    put_value(out, cast(u32) NAV_FORMAT);
    put_value(out, mesh.settings);
    put_value(out, mesh.origin);
    put_value(out, mesh.grid_width);
    put_value(out, mesh.grid_depth);
    put_value(out, mesh.tiles_x);
    put_value(out, mesh.tiles_z);
    put_value(out, mesh.stats);
    put_value(out, cast(s64) mesh.tiles.count);

    for *tile: mesh.tiles {
        put_value(out, tile.x);
        put_value(out, tile.z);
        put_array(out, tile.polys);
        put_array(out, tile.vertices);
    }

    put_array(out, mesh.off_mesh_links);
}

// Makes a mesh from bytes written by `save_navmesh`. Returns null if the bytes are damaged. Free the
// result with `close`.
load_navmesh :: (bytes: [] u8) -> *Nav_Mesh {
    r := Nav_Reader.{ data = bytes };
    if take_value(*r, u32) != NAV_MAGIC || take_value(*r, u32) != NAV_FORMAT return null;

    mesh := New(Nav_Mesh);
    mesh.settings = take_value(*r, Nav_Build_Settings);
    mesh.origin = take_value(*r, Vec3);
    mesh.grid_width = take_value(*r, s32);
    mesh.grid_depth = take_value(*r, s32);
    mesh.tiles_x = take_value(*r, s32);
    mesh.tiles_z = take_value(*r, s32);
    mesh.stats = take_value(*r, Nav_Bake_Stats);
    tiles := take_value(*r, s64);

    if !r.ok || tiles < 0 || tiles != cast(s64) mesh.tiles_x * mesh.tiles_z {
        close(mesh);
        return null;
    }

    for 0..tiles - 1 {
        tile: Nav_Tile;
        tile.x = take_value(*r, s32);
        tile.z = take_value(*r, s32);
        take_array(*r, *tile.polys);
        take_array(*r, *tile.vertices);
        array_add(*mesh.tiles, tile);
    }

    take_array(*r, *mesh.off_mesh_links);

    valid := r.ok;
    if valid for *tile: mesh.tiles for poly : tile.polys {
        if poly.vertex_count < 3 || poly.first_vertex < 0 || poly.first_vertex + poly.vertex_count > tile.vertices.count valid = false;
    }

    if !valid {
        close(mesh);
        return null;
    }

    assemble(mesh);

    return mesh;
}

// A 64-bit hash of a mesh's polygons, vertices and links. Meshes baked from the same input have the
// same hash on every target.
navmesh_hash :: (mesh: *Nav_Mesh) -> u64 {
    h: u64 = 0xcbf29ce484222325;

    for *p: mesh.polys {
        hash_u32(*h, cast(u32) p.vertex_count);
        hash_u32(*h, cast(u32) p.area);
        hash_s32(*h, p.region);
        hash_vec(*h, p.center);
        for k: 0..3 hash_s32(*h, p.cells[k]);
        for k: 0..p.vertex_count - 1 hash_vec(*h, mesh.vertices[p.first_vertex + k]);
    }

    for *l: mesh.links {
        hash_s32(*h, l.to);
        hash_s32(*h, l.edge);
        hash_u32(*h, cast(u32) l.kind);
        hash_vec(*h, l.a);
        hash_vec(*h, l.b);
    }

    return h;
}

#scope_module

// The bits of a float.
float_bits :: inline (f: float) -> u32 {
    v := f;
    return (cast(*u32) *v).*;
}

// Mixes four bytes into an FNV-1a hash.
hash_u32 :: (h: *u64, v: u32) {
    for k: 0..3 {
        h.* ^= (cast(u64) (v >> cast(u32) (k * 8))) & 0xFF;
        h.* *= 0x100000001b3;
    }
}

// Mixes a signed number into the hash.
hash_s32 :: (h: *u64, v: s32) {
    wide: s64 = v;
    wide &= 0xFFFF_FFFF;
    hash_u32(h, cast(u32) wide);
}

// Mixes a vector's bits into the hash.
hash_vec :: (h: *u64, v: Vec3) {
    hash_u32(h, float_bits(v.x));
    hash_u32(h, float_bits(v.y));
    hash_u32(h, float_bits(v.z));
}

// Appends raw bytes.
put_bytes :: (out: *[..] u8, src: *void, bytes: int) {
    if bytes <= 0 return;
    start := out.count;
    array_resize(out, start + bytes);
    memcpy(out.data + start, src, bytes);
}

// Appends one plain value.
put_value :: (out: *[..] u8, value: $T) {
    v := value;
    put_bytes(out, *v, size_of(T));
}

// Appends an array of plain values: its count, then its items.
put_array :: (out: *[..] u8, a: [] $T) {
    put_value(out, cast(s64) a.count);
    put_bytes(out, a.data, a.count * size_of(T));
}

// A cursor over saved bytes.
Nav_Reader :: struct {
    data: [] u8;
    at: int;
    ok: bool = true;
}

// Reads one plain value.
take_value :: (r: *Nav_Reader, $T: Type) -> T {
    v: T;

    if r.at + size_of(T) > r.data.count {
        r.ok = false;
        return v;
    }

    memcpy(*v, r.data.data + r.at, size_of(T));
    r.at += size_of(T);

    return v;
}

// Reads an array saved with `put_array`, replacing the contents of `a`.
take_array :: (r: *Nav_Reader, a: *[..] $T) {
    n := take_value(r, s64);
    bytes := n * size_of(T);

    if !r.ok || n < 0 || r.at + bytes > r.data.count {
        r.ok = false;
        return;
    }

    array_resize(a, n);
    if bytes > 0 memcpy(a.data, r.data.data + r.at, bytes);

    r.at += bytes;
}
