#scope_file

#import "Objective_C";

#scope_export

// Loads the Objective_C classes Metal needs. Call it once before the first Metal call.
//
// ```jai,only(macos) no_run
// init_metal();
// device := MTLCreateSystemDefaultDevice();
// ```
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:39:33]
init_metal :: () {
    init_objective_c();
    assert(objc_getClass("MTLTextureDescriptor") != null, "Metal.framework did not load");
}

// Returns a color with the given components.
MTLClearColorMake :: (red: float64, green: float64, blue: float64, alpha: float64) -> MTLClearColor {
    return MTLClearColor.{ red, green, blue, alpha };
}

// Returns the point `x`, `y`, `z`.
MTLOriginMake :: inline (x: NSUInteger, y: NSUInteger, z: NSUInteger) -> MTLOrigin {
    return MTLOrigin.{ x, y, z };
}

// Returns the region of `width` elements that starts at `x`.
MTLRegionMake1D :: inline (x: NSUInteger, width: NSUInteger) -> MTLRegion {
    return MTLRegion.{ MTLOrigin.{ x, 0, 0 }, MTLSize.{ width, 1, 1 } };
}

// Returns the region of `width` by `height` elements that starts at `x`, `y`.
MTLRegionMake2D :: inline (x: NSUInteger, y: NSUInteger, width: NSUInteger, height: NSUInteger) -> MTLRegion {
    return MTLRegion.{ MTLOrigin.{ x, y, 0 }, MTLSize.{ width, height, 1 } };
}

// Returns the region of `width` by `height` by `depth` elements that starts at `x`, `y`, `z`.
MTLRegionMake3D :: inline (x: NSUInteger, y: NSUInteger, z: NSUInteger, width: NSUInteger, height: NSUInteger, depth: NSUInteger) -> MTLRegion {
    return MTLRegion.{ MTLOrigin.{ x, y, z }, MTLSize.{ width, height, depth } };
}

// Returns the sample position `x`, `y`.
MTLSamplePositionMake :: inline (x: float, y: float) -> MTLSamplePosition {
    return MTLSamplePosition.{ x, y };
}

// Returns the size `width`, `height`, `depth`.
MTLSizeMake :: inline (width: NSUInteger, height: NSUInteger, depth: NSUInteger) -> MTLSize {
    return MTLSize.{ width, height, depth };
}
