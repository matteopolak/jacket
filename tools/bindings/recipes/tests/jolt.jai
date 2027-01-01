// Run by tools/bindings/recipe_tests.py for each tested version of the `jolt` recipe.

#import "Basic";
#import "Extensions/Bindings/Jolt";
#import "Math";

// Two layers: what never moves, and what does.
STILL :: 0;
MOVING :: 1;

main :: () {
    JPH_RegisterDefaultAllocator();
    JPH_CreateFactory();
    JPH_RegisterTypes();

    defer {
        JPH_UnregisterTypes();
        JPH_DestroyFactory();
    }

    // The two threads take turns on one where there are no others.
    threads := JobSystemThreadPoolConfig.{ maxJobs = 2048, maxBarriers = 8, numThreads = 2 };
    jobs := JPH_JobSystemThreadPool_Create(*threads);
    temporary := JPH_TempAllocatorImpl_Create(10 * 1024 * 1024);

    defer {
        JPH_TempAllocator_Destroy(temporary);
        JPH_JobSystem_Destroy(jobs);
    }

    // Moving bodies hit both layers, still ones only the moving.
    pairs := JPH_ObjectLayerPairFilterTable_Create(2);

    JPH_ObjectLayerPairFilterTable_EnableCollision(pairs, MOVING, STILL);
    JPH_ObjectLayerPairFilterTable_EnableCollision(pairs, MOVING, MOVING);
    broad := JPH_BroadPhaseLayerInterfaceTable_Create(2, 2);

    JPH_BroadPhaseLayerInterfaceTable_MapObjectToBroadPhaseLayer(broad, STILL, STILL);
    JPH_BroadPhaseLayerInterfaceTable_MapObjectToBroadPhaseLayer(broad, MOVING, MOVING);
    against := JPH_ObjectVsBroadPhaseLayerFilterTable_Create(broad, 2, pairs, 2);

    settings := JPH_PhysicsSystemSettings.{
        maxBodies = 64,
        maxBodyPairs = 64,
        maxContactConstraints = 64,
        broadPhaseLayerInterface = broad,
        objectLayerPairFilter = pairs,
        objectVsBroadPhaseLayerFilter = against,
    };
    system := JPH_PhysicsSystem_Create(*settings);

    defer JPH_PhysicsSystem_Destroy(system);

    bodies := JPH_PhysicsSystem_GetBodyInterface(system);

    half := JPH_Vec3.{ 10, 1, 10 };
    floor := JPH_BoxShape_Create(*half, 0.05);
    ball := JPH_SphereShape_Create(0.5);

    add :: (bodies: *JPH_BodyInterface, shape: *JPH_Shape, y: float, motion: JPH_MotionType, layer: JPH_ObjectLayer) -> JPH_BodyID {
        position := JPH_RVec3.{ 0, y, 0 };
        rotation := JPH_Quat.{ 0, 0, 0, 1 };
        creation := JPH_BodyCreationSettings_Create3(shape, *position, *rotation, motion, layer);

        defer JPH_BodyCreationSettings_Destroy(creation);

        return JPH_BodyInterface_CreateAndAddBody(bodies, creation, .Activate);
    }

    // The floor's top is at 0, and the ball starts above it.
    ground := add(bodies, cast(*JPH_Shape) floor, -1, .Static, STILL);
    dropped := add(bodies, cast(*JPH_Shape) ball, 3, .Dynamic, MOVING);

    for 1..120 {
        error := JPH_PhysicsSystem_Update(system, 1.0 / 60.0, 1, temporary, jobs);

        assert(error == .None);
    }

    position: JPH_RVec3;

    JPH_BodyInterface_GetPosition(bodies, dropped, *position);
    // It fell, and rests on the floor.
    assert(abs(position.y - 0.5) < 0.05, "%", position.y);

    JPH_BodyInterface_RemoveAndDestroyBody(bodies, dropped);
    JPH_BodyInterface_RemoveAndDestroyBody(bodies, ground);

    print("ok\n");
}
