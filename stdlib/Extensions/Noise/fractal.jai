// Fractal layering and domain warping: sums of noise at growing frequencies, and noise that bends
// the coordinates of other noise.

// Which basic noise [fbm], [ridged], [turbulence] and [warp] layer. `GRADIENT` is [gradient_noise],
// `SIMPLEX` is [simplex_noise] and `VALUE` is [value_noise]. All three give values in [-1, 1], but
// for the rare points where 3D and 4D [gradient_noise] reach about 1.04 in magnitude.
Noise_Kind :: enum u8 {
    GRADIENT;
    SIMPLEX;
    VALUE;
}

// How layers (octaves) of noise are stacked. Each octave is the basic noise sampled at a higher
// frequency and added with a smaller weight, so big shapes carry fine detail.
//
// - `octaves`: how many layers; at least 1. Each one costs a full noise evaluation, and past 8 or
//   so the extra detail is smaller than a pixel.
// - `lacunarity`: how much the frequency grows per octave; 2 doubles it. Values from about 1.5 to 3
//   look natural.
// - `gain`: how much the weight shrinks per octave; 0.5 halves it. Lower is smoother, higher is
//   rougher (near 1 gives static).
//
// ```jai
// f := Fractal.{ octaves = 6, gain = 0.45 };
// assert(f.lacunarity == 2);
// ```
Fractal :: struct {
    octaves: s32 = 4;
    lacunarity: float32 = 2;
    gain: float32 = 0.5;
}

// ---- Sampling ----

// One evaluation of the chosen basic noise at a 2D, 3D or 4D point: the same as calling
// [gradient_noise], [simplex_noise] or [value_noise] directly, with its range.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(1);
// p := Vec2.{ 0.3, 0.7 };
// assert(sample_noise(*n, p, .SIMPLEX) == simplex_noise(*n, p));
// ```
sample_noise :: (n: *Noise, p: $V/Vec, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    if kind == .SIMPLEX return simplex_noise(n, p);
    if kind == .VALUE return value_noise(n, p);
    return gradient_noise(n, p);
}

// Fractal Brownian motion: the sum of `fractal.octaves` layers of noise, each sampled at
// `lacunarity` times the frequency of the one before and weighted `gain` times as much. The result
// is divided by the total weight, so it keeps the range of the basic noise however many octaves you
// use. Use it for terrain heights, clouds and any natural-looking variation.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(11);
// h := fbm(*n, Vec2.{ 12.5, 40.25 } * 0.05, .{ octaves = 5 }, .SIMPLEX);
// assert(h >= -1 && h <= 1);
// one := fbm(*n, Vec2.{ 0.4, 0.6 }, .{ octaves = 1 });
// assert(one == gradient_noise(*n, Vec2.{ 0.4, 0.6 })); // a single octave is the basic noise
// ```
fbm :: (n: *Noise, p: $V/Vec, fractal := Fractal.{}, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    return layered(n, p, fractal, kind, .SUM);
}

// Ridged noise: sharp crests where the basic noise crosses zero, like mountain ridges or lightning.
// Each octave is `(1 - |noise|)^2`, so the peaks are the zero crossings and they are narrow. The
// result is in [0, 1], 1 on a crest.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(11);
// r := ridged(*n, Vec2.{ 3.3, 1.1 }, .{ octaves = 4 });
// assert(r >= 0 && r <= 1);
// ```
ridged :: (n: *Noise, p: $V/Vec, fractal := Fractal.{}, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    return layered(n, p, fractal, kind, .RIDGED);
}

// Turbulence: the sum of the absolute values of the octaves, which turns every zero crossing into
// a crease. It looks like billowing smoke or marble veins. The result is in [0, 1] (up to about 1.04
// with 3D or 4D gradient noise); subtract 0.5 to center it.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(11);
// t := turbulence(*n, Vec3.{ 1.3, 2.1, 0.4 }, .{ octaves = 4 });
// assert(t >= 0 && t <= 1);
// ```
turbulence :: (n: *Noise, p: $V/Vec, fractal := Fractal.{}, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    return layered(n, p, fractal, kind, .TURBULENCE);
}

// A repeating [fbm]: the result at `p` equals the result at `p + period` along each axis. Every
// octave must repeat too, so `lacunarity` is rounded to a whole number (at least 1) and each
// octave's period is the previous one's times it. `period` is in cells of the first octave.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(11);
// f := Fractal.{ octaves = 3 };
// a := fbm_tiled(*n, Vec2.{ 0.3, 0.2 }, IVec2.{ 4, 4 }, f);
// b := fbm_tiled(*n, Vec2.{ 4.3, 4.2 }, IVec2.{ 4, 4 }, f);
// assert(approx_equal(a, b, 1.0e-5));
// ```
fbm_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32), fractal := Fractal.{}, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    return layered_tiled(n, p, period, fractal, kind, .SUM);
}

// A repeating [ridged]; the same rules as [fbm_tiled]. The result is in [0, 1].
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(11);
// a := ridged_tiled(*n, Vec2.{ 0.3, 0.2 }, IVec2.{ 4, 4 });
// b := ridged_tiled(*n, Vec2.{ 4.3, 4.2 }, IVec2.{ 4, 4 });
// assert(approx_equal(a, b, 1.0e-5));
// ```
ridged_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32), fractal := Fractal.{}, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    return layered_tiled(n, p, period, fractal, kind, .RIDGED);
}

// A repeating [turbulence]; the same rules as [fbm_tiled]. The range is that of [turbulence].
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(11);
// a := turbulence_tiled(*n, Vec2.{ 0.3, 0.2 }, IVec2.{ 4, 4 });
// b := turbulence_tiled(*n, Vec2.{ 4.3, 4.2 }, IVec2.{ 4, 4 });
// assert(approx_equal(a, b, 1.0e-5));
// ```
turbulence_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32), fractal := Fractal.{}, kind := Noise_Kind.GRADIENT) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    return layered_tiled(n, p, period, fractal, kind, .TURBULENCE);
}

// ---- Domain warping ----

// Moves `p` by an amount that is itself noise: each coordinate is shifted by `strength` times an
// [fbm] sample taken at its own unrelated place in the noise. Feed the result to another noise
// call to bend straight features into swirls and rivers. The shift of each coordinate is in
// [-strength, strength], so the warped point is never farther than `strength` from `p` along any axis
// (4% farther at rare points with 3D or 4D gradient noise).
// `fractal` and `kind` choose the noise that moves the point; two octaves are enough.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(21);
// p := Vec2.{ 5.5, 9.25 };
// q := warp(*n, p, 2.0);
// assert(max_element(abs(q - p)) <= 2);
// height := fbm(*n, q * 0.1); // terrain bent by the warp
// assert(height >= -1 && height <= 1);
// ```
warp :: (n: *Noise, p: $V/Vec, strength: float32, fractal := Fractal.{ octaves = 2 }, kind := Noise_Kind.GRADIENT) -> V #modify {
    return vector_is_float32(V, 2, 4);
} {
    result := p;

    for 0..V.N - 1 {
        shifted := p + warp_offset(V, it);
        result.e[it] += strength * fbm(n, shifted, fractal, kind);
    }

    return result;
}

#scope_module

Layering :: enum u8 {
    SUM;
    RIDGED;
    TURBULENCE;
}

// Where the shift of axis `axis` samples the noise: far from `p` and from the other axes' samples.
warp_offset :: ($V: Type, axis: s64) -> V {
    OFFSETS :: float32.[
        17.1, 3.7, 9.2, 5.5,
        -8.3, 21.4, 2.6, 12.9,
        6.4, -14.8, 19.3, 7.7,
        24.2, 11.6, -5.9, 15.1,
    ];

    result: V;

    for 0..V.N - 1 {
        result.e[it] = OFFSETS[axis * 4 + it];
    }

    return result;
}

// One octave's contribution for the layering mode.
octave_term :: inline (value: float32, mode: Layering) -> float32 {
    if mode == .RIDGED {
        ridge := 1 - Math.abs(value);
        return ridge * ridge;
    }

    if mode == .TURBULENCE return Math.abs(value);

    return value;
}

layered :: (n: *Noise, p: $V/Vec, fractal: Fractal, kind: Noise_Kind, mode: Layering) -> float32 {
    sum: float32 = 0;
    total: float32 = 0;
    weight: float32 = 1;
    frequency: float32 = 1;

    for 1..max(fractal.octaves, 1) {
        sum += weight * octave_term(sample_noise(n, p * frequency, kind), mode);
        total += weight;
        weight *= fractal.gain;
        frequency *= fractal.lacunarity;
    }

    return sum / total;
}

layered_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32), fractal: Fractal, kind: Noise_Kind, mode: Layering) -> float32 {
    sum: float32 = 0;
    total: float32 = 0;
    weight: float32 = 1;
    frequency: s32 = 1;
    growth := max(cast(s32) Math.floor(fractal.lacunarity + 0.5), 1);

    for 1..max(fractal.octaves, 1) {
        scaled := p * cast(float32) frequency;
        scaled_period := period * frequency;
        value: float32 = ---;

        if kind == .SIMPLEX {
            value = simplex_noise_tiled(n, scaled, convert(V, scaled_period));
        } else if kind == .VALUE {
            value = value_noise_tiled(n, scaled, scaled_period);
        } else {
            value = gradient_noise_tiled(n, scaled, scaled_period);
        }

        sum += weight * octave_term(value, mode);
        total += weight;
        weight *= fractal.gain;
        frequency *= growth;
    }

    return sum / total;
}
