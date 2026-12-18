// Interest management: which entities a client needs to hear about.
//
// Entities are filed in a uniform grid of cells each snapshot. A client asks for the cells around
// its player, so the work is proportional to what is nearby rather than to the world.

Grid_Entry :: struct {
    key: u64;
    slot: u32;
}

// A uniform grid of entity slots, sorted by cell.
Interest_Grid :: struct {
    cell_size: float = 16;
    entries: [..] Grid_Entry;
}

// Releases the grid's memory.
free_grid :: (grid: *Interest_Grid) {
    array_free(grid.entries);
}

#scope_module

cell_coordinate :: inline (value: float, size: float) -> s32 {
    return cast(s32) floor(value / size);
}

cell_key :: inline (x: s32, y: s32, z: s32) -> u64 {
    mask :: 0x1F_FFFF;
    bias :: 1 << 20;
    cx := cast(u64) cast,no_check(u32) ((x + bias) & mask);
    cy := cast(u64) cast,no_check(u32) ((y + bias) & mask);
    cz := cast(u64) cast,no_check(u32) ((z + bias) & mask);

    return (cx << 42) | (cy << 21) | cz;
}

// Files every positioned, not always-relevant entity into its cell.
build_grid :: (net: *Net) {
    grid := *net.grid;
    grid.cell_size = net.config.cell_size;
    grid.entries.count = 0;
    net.always_relevant.count = 0;

    for net.entities {
        if it.id == 0 continue;

        if it.always {
            array_add(*net.always_relevant, cast(u32) it_index);
            continue;
        }

        p := it.position;
        key := cell_key(cell_coordinate(p.x, grid.cell_size), cell_coordinate(p.y, grid.cell_size),
                        cell_coordinate(p.z, grid.cell_size));

        array_add(*grid.entries, .{ key, cast(u32) it_index });
    }

    quick_sort(grid.entries, (a: Grid_Entry, b: Grid_Entry) -> s64 {
        if a.key != b.key return ifx a.key < b.key then -1 else 1;
        if a.slot != b.slot return ifx a.slot < b.slot then -1 else 1;
        return 0;
    });
}

// Appends the slots of every entity in a cell within `radius` of `center`.
grid_query :: (grid: *Interest_Grid, center: Vec3, radius: float, out: *[..] u32) {
    n := cast(s32) ceil(radius / grid.cell_size);
    cx := cell_coordinate(center.x, grid.cell_size);
    cy := cell_coordinate(center.y, grid.cell_size);
    cz := cell_coordinate(center.z, grid.cell_size);

    cells := cast(s64) (2 * n + 1) * (2 * n + 1) * (2 * n + 1);

    // A huge radius would visit more cells than there are entries: scan them all instead.
    if cells > grid.entries.count {
        for grid.entries array_add(out, it.slot);
        return;
    }

    for x: cx - n..cx + n for y : cy - n..cy + n for z : cz - n..cz + n {
        key := cell_key(x, y, z);

        // First entry with this key.
        low := 0;
        high := grid.entries.count;

        while low < high {
            mid := (low + high) / 2;
            if grid.entries[mid].key < key low = mid + 1;
            else high = mid;
        }

        while low < grid.entries.count && grid.entries[low].key == key {
            array_add(out, grid.entries[low].slot);
            low += 1;
        }
    }
}
