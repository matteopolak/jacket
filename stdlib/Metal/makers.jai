#scope_file
#import "Objective_C";

#scope_export

// The bits of an `MTLResourceOptions` that hold a resource's `MTLCPUCacheMode`, and where they start.
MTLResourceCPUCacheModeShift :: 0;
MTLResourceCPUCacheModeMask :: 0xf << MTLResourceCPUCacheModeShift;

// The bits of an `MTLResourceOptions` that hold a resource's `MTLStorageMode`, and where they start.
//
// ```jai,only(macos)
// options := MTLResourceStorageModePrivate;
// assert((options & MTLResourceStorageModeMask) >> MTLResourceStorageModeShift == xx MTLStorageModePrivate);
// ```
MTLResourceStorageModeShift :: 4;
MTLResourceStorageModeMask :: 0xf << MTLResourceStorageModeShift;

// The bits of an `MTLResourceOptions` that hold a resource's `MTLHazardTrackingMode`, and where they start.
MTLResourceHazardTrackingModeShift :: 8;
MTLResourceHazardTrackingModeMask :: 0x3 << MTLResourceHazardTrackingModeShift;

// The name `MTLBindingAccess` had before macOS 13.
MTLArgumentAccess :: MTLBindingAccess;

// The block Metal calls when a GPU is added or removed.
MTLDeviceNotificationHandler :: *Objective_C_Block_Basic;

// The point `x`, `y`, `z` of an acceleration structure's vertex.
//
// ```jai,only(macos)
// top := MTLPackedFloat3Make(0, 1, 0);
// ```
// Sources: [@spec-apple-metal, MTLPackedFloat3Make]
MTLPackedFloat3Make :: inline (x: float32, y: float32, z: float32) -> MTLPackedFloat3 {
    point: MTLPackedFloat3;
    point.x = x;
    point.y = y;
    point.z = z;

    return point;
}

// The rotation with the vector part `x`, `y`, `z` and the scalar part `w`.
//
// ```jai,only(macos)
// identity := MTLPackedFloatQuaternionMake(0, 0, 0, 1);
// ```
// Sources: [@spec-apple-metal, MTLPackedFloatQuaternionMake]
MTLPackedFloatQuaternionMake :: inline (x: float32, y: float32, z: float32, w: float32) -> MTLPackedFloatQuaternion {
    rotation: MTLPackedFloatQuaternion;
    rotation.x = x;
    rotation.y = y;
    rotation.z = z;
    rotation.w = w;

    return rotation;
}

// The `length` commands of an indirect command buffer from the one at `location`.
//
// ```jai,only(macos)
// first_ten := MTLIndirectCommandBufferExecutionRangeMake(0, 10);
// ```
// Sources: [@spec-apple-metal, MTLIndirectCommandBufferExecutionRangeMake]
MTLIndirectCommandBufferExecutionRangeMake :: inline (location: u32, length: u32) -> MTLIndirectCommandBufferExecutionRange {
    return .{ location = location, length = length };
}

// The color a render pass clears an attachment to, each component from 0 to 1 for a normalized format.
//
// ```jai,only(macos)
// black := MTLClearColorMake(0, 0, 0, 1);
// ```
// Sources: [@spec-apple-metal, MTLClearColorMake]
MTLClearColorMake :: inline (red: float64, green: float64, blue: float64, alpha: float64) -> MTLClearColor {
    return .{ red = red, green = green, blue = blue, alpha = alpha };
}

// Which channel of a texture each channel that a shader reads comes from.
//
// ```jai,only(macos)
// swapped := MTLTextureSwizzleChannelsMake(MTLTextureSwizzleBlue, MTLTextureSwizzleGreen, MTLTextureSwizzleRed, MTLTextureSwizzleAlpha);
// ```
// Sources: [@spec-apple-metal, MTLTextureSwizzleChannelsMake]
MTLTextureSwizzleChannelsMake :: inline (r: MTLTextureSwizzle, g: MTLTextureSwizzle, b: MTLTextureSwizzle, a: MTLTextureSwizzle) -> MTLTextureSwizzleChannels {
    return .{ red = r, green = g, blue = b, alpha = a };
}

// The pixel or thread at `x`, `y`, `z`.
//
// ```jai,only(macos)
// corner := MTLOriginMake(0, 0, 0);
// ```
// Sources: [@spec-apple-metal, MTLOriginMake]
MTLOriginMake :: inline (x: NSUInteger, y: NSUInteger, z: NSUInteger) -> MTLOrigin {
    return .{ x = x, y = y, z = z };
}

// A size in pixels or threads; `height` and `depth` are 1 for fewer dimensions.
//
// ```jai,only(macos)
// line := MTLSizeMake(64, 1, 1);
// ```
// Sources: [@spec-apple-metal, MTLSizeMake]
MTLSizeMake :: inline (width: NSUInteger, height: NSUInteger, depth: NSUInteger) -> MTLSize {
    return .{ width = width, height = height, depth = depth };
}

// The `width` pixels of a one-dimensional texture from `x`.
//
// ```jai,only(macos)
// first_half := MTLRegionMake1D(0, 128);
// ```
// Sources: [@spec-apple-metal, MTLRegionMake1D]
MTLRegionMake1D :: inline (x: NSUInteger, width: NSUInteger) -> MTLRegion {
    return MTLRegionMake3D(x, 0, 0, width, 1, 1);
}

// The `width` by `height` pixels of a two-dimensional texture from `x`, `y`.
//
// ```jai,only(macos)
// whole := MTLRegionMake2D(0, 0, 256, 256);
// ```
// Sources: [@spec-apple-metal, MTLRegionMake2D]
MTLRegionMake2D :: inline (x: NSUInteger, y: NSUInteger, width: NSUInteger, height: NSUInteger) -> MTLRegion {
    return MTLRegionMake3D(x, y, 0, width, height, 1);
}

// The `width` by `height` by `depth` pixels of a three-dimensional texture from `x`, `y`, `z`.
//
// ```jai,only(macos)
// cube := MTLRegionMake3D(0, 0, 0, 32, 32, 32);
// ```
// Sources: [@spec-apple-metal, MTLRegionMake3D]
MTLRegionMake3D :: inline (x: NSUInteger, y: NSUInteger, z: NSUInteger, width: NSUInteger, height: NSUInteger, depth: NSUInteger) -> MTLRegion {
    return .{ origin = MTLOriginMake(x, y, z), size = MTLSizeMake(width, height, depth) };
}

// A sample's place in its pixel, each of `x` and `y` from 0 up to 1.
//
// ```jai,only(macos)
// center := MTLSamplePositionMake(0.5, 0.5);
// ```
// Sources: [@spec-apple-metal, MTLSamplePositionMake]
MTLSamplePositionMake :: inline (x: float32, y: float32) -> MTLSamplePosition {
    return .{ x = x, y = y };
}

// A point of a rasterization rate map, in the coordinates of its screen or of one of its layers.
//
// ```jai,only(macos)
// point := MTLCoordinate2DMake(10, 20);
// ```
// Sources: [@spec-apple-metal, MTLCoordinate2DMake]
MTLCoordinate2DMake :: inline (x: float32, y: float32) -> MTLCoordinate2D {
    return .{ x = x, y = y };
}
