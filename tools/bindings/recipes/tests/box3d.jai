// Run by tools/bindings/recipe_tests.py for each tested version of the `box3d` recipe.

#import "Basic";
#import "Extensions/Bindings/Box3D";

main :: () {
    version := b3GetVersion();

    print("version %.%.%\n", version.major, version.minor, version.revision);

    world_def := b3DefaultWorldDef();
    world_def.gravity = .{ 0, -10, 0 };
    world := b3CreateWorld(*world_def);

    defer b3DestroyWorld(world);

    // A floor with its top at height 0, and a ball of radius 0.5 above it.
    floor_def := b3DefaultBodyDef();
    floor_def.position = .{ 0, -1, 0 };
    floor := b3CreateBody(world, *floor_def);
    box := b3MakeBoxHull(10, 1, 10);
    shape_def := b3DefaultShapeDef();

    b3CreateHullShape(floor, *shape_def, *box.base);

    ball_def := b3DefaultBodyDef();
    ball_def.type = .dynamicBody;
    ball_def.position = .{ 0, 4, 0 };
    ball := b3CreateBody(world, *ball_def);
    sphere: b3Sphere;
    sphere.radius = 0.5;
    b3CreateSphereShape(ball, *shape_def, *sphere);

    for 1..30 b3World_Step(world, 1.0 / 60, 4);

    assert(b3Body_GetPosition(ball).y < 3);
    assert(b3Body_GetLinearVelocity(ball).y < -4);

    for 1..210 b3World_Step(world, 1.0 / 60, 4);

    rest := b3Body_GetPosition(ball);

    assert(rest.y > 0.45 && rest.y < 0.55, "the ball is at %", rest.y);
    assert(b3Body_GetContactCapacity(ball) > 0);

    // A ray from above hits the top of the resting ball first.
    hit := b3World_CastRayClosest(world, .{ 0, 5, 0 }, .{ 0, -10, 0 }, b3DefaultQueryFilter());

    assert(hit.hit);
    assert(abs(hit.point.y - (rest.y + 0.5)) < 0.01);

    // An inline function of the header: a quarter turn about z takes x to y.
    turn := b3MakeQuatFromAxisAngle(.{ 0, 0, 1 }, PI / 2);
    turned := b3RotateVector(turn, .{ 1, 0, 0 });

    assert(abs(b3Dot(turned, .{ 0, 1, 0 }) - 1) < 0.001);

    // A contact id goes through the three integers that a program stores it as.
    contact: b3ContactId;
    contact.index1 = 7;
    contact.generation = 3;
    values: [3] u32;

    b3StoreContactId(contact, *values);
    loaded := b3LoadContactId(*values);

    assert(loaded.index1 == 7 && loaded.generation == 3);

    print("ok\n");
}

#import "Math";
