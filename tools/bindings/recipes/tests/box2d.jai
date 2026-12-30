// Run by tools/bindings/recipe_tests.py for each tested version of the `box2d` recipe.

#import "Basic";
#import "Extensions/Bindings/Box2D";
#import "Math";

main :: () {
    version := b2GetVersion();

    print("version %.%.%\n", version.major, version.minor, version.revision);

    // The headers' inline math.
    sum := b2Add(.{ 1, 2 }, .{ 3, 4 });

    assert(sum.x == 4 && sum.y == 6);
    quarter := b2MakeRot(PI / 2);
    turned := b2RotateVector(quarter, .{ 1, 0 });

    assert(abs(turned.x) < 0.001 && abs(turned.y - 1) < 0.001);

    // A ball falls under gravity. The two workers take turns on one thread where there are no others.
    world_def := b2DefaultWorldDef();
    world_def.workerCount = 2;
    world := b2CreateWorld(*world_def);

    defer b2DestroyWorld(world);

    body_def := b2DefaultBodyDef();
    body_def.type = .b2_dynamicBody;
    body := b2CreateBody(world, *body_def);
    shape_def := b2DefaultShapeDef();
    circle: b2Circle;
    circle.radius = 0.5;
    b2CreateCircleShape(body, *shape_def, *circle);

    for 1..30 b2World_Step(world, 1.0 / 60.0, 4);

    assert(b2Body_GetPosition(body).y < -0.5);

    // It lands on a floor whose top is at -4, and rests there.
    floor_def := b2DefaultBodyDef();
    floor_def.position.y = -5;
    floor := b2CreateBody(world, *floor_def);
    box := b2MakeBox(10, 1);

    b2CreatePolygonShape(floor, *shape_def, *box);

    for 1..300 b2World_Step(world, 1.0 / 60.0, 4);

    assert(abs(b2Body_GetPosition(body).y + 3.5) < 0.01);
    assert(abs(b2Body_GetLinearVelocity(body).y) < 0.01);

    // A contact id goes through the three integers that a program stores it as.
    contact: b2ContactId;
    contact.index1 = 7;
    contact.generation = 3;
    values: [3] u32;

    b2StoreContactId(contact, *values);
    loaded := b2LoadContactId(*values);

    assert(loaded.index1 == 7 && loaded.generation == 3);

    print("ok\n");
}
