// Run by tools/bindings/recipe_tests.py for each tested version of the `box2d` recipe.

#import "Basic";
#import "Extensions/Bindings/Box2D";

main :: () {
    version := b2GetVersion();

    print("version %.%.%\n", version.major, version.minor, version.revision);

    // A ball falls under gravity.
    world_def := b2DefaultWorldDef();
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
    print("ok\n");
}
