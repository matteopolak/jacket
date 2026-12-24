// Independent SDK ownership/label cross-check. No Jai wrapper field is assumed.
#import <Metal/Metal.h>
#include <stdbool.h>
#include <stdint.h>

// Where the CPU can read a texture: only Apple's GPUs have shared ones.
#if defined(__aarch64__)
static const MTLStorageMode readable = MTLStorageModeShared;
#else
static const MTLStorageMode readable = MTLStorageModeManaged;
#endif

static id<MTLDevice> device;
static id<MTLTexture> own_texture;
static id<MTLHeap> heap;
static id<MTLTexture> heap_texture;

void binding_resource_finish(void) {
  [heap_texture release];
  heap_texture = nil;
  [own_texture release];
  own_texture = nil;
  [heap release];
  heap = nil;
  [device release];
  device = nil;
}

// Every real GPU of a Mac has heaps. The virtual one of an Intel Mac's virtual machine belongs to no
// family and gives a heap texture no size.
bool binding_resource_has_heaps(void) {
  if ([device supportsFamily:MTLGPUFamilyMac2] ||
      [device supportsFamily:MTLGPUFamilyApple1])
    return true;
  MTLTextureDescriptor *descriptor = [MTLTextureDescriptor
      texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                   width:4
                                  height:4
                               mipmapped:NO];
  descriptor.storageMode = MTLStorageModePrivate;
  return [device heapTextureSizeAndAlignWithDescriptor:descriptor].size != 0;
}

bool binding_resource_init(void) {
  if (device)
    return false;
  device = MTLCreateSystemDefaultDevice();
  if (!device)
    goto failure;
  MTLTextureDescriptor *descriptor = [MTLTextureDescriptor
      texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                   width:4
                                  height:4
                               mipmapped:NO];
  descriptor.storageMode = readable;
  descriptor.usage = MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget;
  own_texture = [device newTextureWithDescriptor:descriptor];
  if (!own_texture)
    goto failure;
  if (!binding_resource_has_heaps())
    return true;
  descriptor.storageMode = MTLStorageModePrivate;
  MTLSizeAndAlign requirement =
      [device heapTextureSizeAndAlignWithDescriptor:descriptor];
  if (!requirement.size || !requirement.align)
    goto failure;
  MTLHeapDescriptor *heap_descriptor = [[MTLHeapDescriptor alloc] init];
  if (!heap_descriptor)
    goto failure;
  heap_descriptor.storageMode = MTLStorageModePrivate;
  heap_descriptor.size = requirement.size;
  heap = [device newHeapWithDescriptor:heap_descriptor];
  [heap_descriptor release];
  if (!heap)
    goto failure;
  heap_texture = [heap newTextureWithDescriptor:descriptor];
  if (!heap_texture)
    goto failure;
  return true;
failure:
  binding_resource_finish();
  return false;
}

void *binding_resource_texture(bool heap_backed) {
  return heap_backed ? heap_texture : own_texture;
}
NSString *binding_resource_label(void) {
  return @"clean bindings texture resource";
}
NSString *binding_resource_alternate_label(void) {
  return @"SDK setter texture label";
}
void binding_resource_sdk_set_label(void *pointer, NSString *label) {
  [(id<MTLTexture>)pointer setLabel:label];
}
bool binding_resource_label_matches(void *pointer, NSString *expected) {
  NSString *actual = [(id<MTLTexture>)pointer label];
  return expected ? [actual isEqualToString:expected] : actual == nil;
}
void *binding_resource_device(void) { return device; }
void *binding_resource_heap(void) { return heap; }
uint64_t binding_resource_allocated_size(void *pointer) {
  return [(id<MTLResource>)pointer allocatedSize];
}
uint64_t binding_resource_cpu_cache_mode(void *pointer) {
  return [(id<MTLResource>)pointer cpuCacheMode];
}
uint64_t binding_resource_storage_mode(void *pointer) {
  return [(id<MTLResource>)pointer storageMode];
}
uint64_t binding_resource_purgeability(void *pointer) {
  return
      [(id<MTLResource>)pointer setPurgeableState:MTLPurgeableStateKeepCurrent];
}
bool binding_resource_is_aliasable(void *pointer) {
  return [(id<MTLResource>)pointer isAliasable];
}
