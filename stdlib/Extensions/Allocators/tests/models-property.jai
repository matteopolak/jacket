// Random operation sequences against a model: the pools and the offset allocator agree with a plain list of what is live.
#import "Basic";
#import "Extensions/Testing";

object_pool_matches_its_model :: (ops: string) {
    model_object_pool(ops);
} @test @property

handle_pool_matches_its_model :: (ops: string) {
    model_handle_pool(ops);
} @test @property

offset_allocator_matches_its_model :: (ops: string) {
    model_offset_allocator(ops);
} @test @property

#if (OS == .LINUX || OS == .MACOS || OS == .WINDOWS) && (CPU == .X64 || CPU == .ARM64) {
    rpmalloc2_matches_its_model :: (ops: string) {
        model_rpmalloc2(ops);
    } @test @property
}
