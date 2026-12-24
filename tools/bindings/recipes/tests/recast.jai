// Run by tools/bindings/recipe_tests.py for each tested version of the `recast` recipe. It builds a navigation mesh of
// a flat floor with Recast and finds a path across it with Detour.

#import "Basic";
#import "Math";
#import "Extensions/Bindings/Recast";

CELL_SIZE :: 0.25;
CELL_HEIGHT :: 0.2;

main :: () {
    data, size := build_tile();

    mesh := dtAllocNavMesh();

    defer dtFreeNavMesh(mesh);

    // The mesh takes the tile's data and frees it.
    assert(succeeded(dtNavMesh.init(mesh, data, size, xx dtTileFlags.DT_TILE_FREE_DATA)));
    path_across(mesh);

    print("ok\n");
}

succeeded :: (status: dtStatus) -> bool {
    return (status & DT_SUCCESS) != 0;
}

build_tile :: () -> data: *u8, size: s32 {
    // A square of 10 by 10, as two triangles that face up.
    verts := float32.[0, 0, 0, 10, 0, 0, 10, 0, 10, 0, 0, 10];
    tris := s32.[0, 2, 1, 0, 3, 2];
    areas: [2] u8;

    ctx: rcContext;

    rcContext.Constructor(*ctx, false);

    low, high: [3] float32;

    rcCalcBounds(verts.data, 4, low.data, high.data);

    width, height: s32;

    rcCalcGridSize(low.data, high.data, CELL_SIZE, *width, *height);
    assert(width == 40 && height == 40, "% %", width, height);

    solid := rcAllocHeightfield();

    defer rcFreeHeightField(solid);

    assert(rcCreateHeightfield(*ctx, solid, width, height, low.data, high.data, CELL_SIZE, CELL_HEIGHT));
    rcMarkWalkableTriangles(*ctx, 45, verts.data, 4, tris.data, 2, areas.data);
    assert(areas[0] == RC_WALKABLE_AREA && areas[1] == RC_WALKABLE_AREA);
    assert(rcRasterizeTriangles(*ctx, verts.data, 4, tris.data, areas.data, 2, solid, 1));

    compact := rcAllocCompactHeightfield();

    defer rcFreeCompactHeightfield(compact);

    // An agent 10 cells high, that climbs 4 and is 2 wide from its middle.
    assert(rcBuildCompactHeightfield(*ctx, 10, 4, solid, compact));
    assert(rcErodeWalkableArea(*ctx, 2, compact));
    assert(rcBuildDistanceField(*ctx, compact));
    assert(rcBuildRegions(*ctx, compact, 0, 8, 20));

    contours := rcAllocContourSet();

    defer rcFreeContourSet(contours);

    assert(rcBuildContours(*ctx, compact, 1.3, 48, contours, xx rcBuildContoursFlags.WALL_EDGES));

    polys := rcAllocPolyMesh();

    defer rcFreePolyMesh(polys);

    assert(rcBuildPolyMesh(*ctx, contours, 6, polys));
    assert(polys.npolys > 0);

    detail := rcAllocPolyMeshDetail();

    defer rcFreePolyMeshDetail(detail);

    assert(rcBuildPolyMeshDetail(*ctx, polys, compact, 1.5, 0.2, detail));

    // A query leaves out polygons that have no flag.
    for 0..polys.npolys - 1 polys.flags[it] = 1;

    params: dtNavMeshCreateParams;
    params.verts = polys.verts;
    params.vertCount = polys.nverts;
    params.polys = polys.polys;
    params.polyFlags = polys.flags;
    params.polyAreas = polys.areas;
    params.polyCount = polys.npolys;
    params.nvp = polys.nvp;
    params.detailMeshes = detail.meshes;
    params.detailVerts = detail.verts;
    params.detailVertsCount = detail.nverts;
    params.detailTris = detail.tris;
    params.detailTriCount = detail.ntris;
    params.walkableHeight = 2;
    params.walkableRadius = 0.5;
    params.walkableClimb = 0.8;
    params.bmin = polys.bmin;
    params.bmax = polys.bmax;
    params.cs = CELL_SIZE;
    params.ch = CELL_HEIGHT;
    params.buildBvTree = true;

    data: *u8;
    size: s32;

    assert(dtCreateNavMeshData(*params, *data, *size));

    return data, size;
}

path_across :: (mesh: *dtNavMesh) {
    query := dtAllocNavMeshQuery();

    defer dtFreeNavMeshQuery(query);

    assert(succeeded(dtNavMeshQuery.init(query, mesh, 256)));

    filter: dtQueryFilter;

    dtQueryFilter.Constructor(*filter);

    reach := float32.[0.5, 1, 0.5];
    start := float32.[1, 0, 1];
    goal := float32.[9, 0, 9];
    from, to: dtPolyRef;

    assert(succeeded(dtNavMeshQuery.findNearestPoly(query, start.data, reach.data, *filter, *from, null)));
    assert(succeeded(dtNavMeshQuery.findNearestPoly(query, goal.data, reach.data, *filter, *to, null)));
    assert(from != 0 && to != 0);

    path: [32] dtPolyRef;
    count: s32;

    assert(succeeded(dtNavMeshQuery.findPath(query, from, to, start.data, goal.data, *filter, path.data, *count, path.count)));
    assert(count > 0 && path[count - 1] == to);

    // Nothing is in the way, so the path is one straight line.
    corners: [3 * 8] float32;
    corner_count: s32;

    assert(succeeded(dtNavMeshQuery.findStraightPath(query, start.data, goal.data, path.data, count,
                                                     corners.data, null, null, *corner_count, 8)));
    assert(corner_count == 2, "%", corner_count);
    assert(abs(corners[3] - 9) < 0.01 && abs(corners[5] - 9) < 0.01);
}
