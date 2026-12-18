// Makes a light waver like a flame: gradient noise over time, so no two lights flicker alike.
Flicker :: struct @Script {
    base: float = 6; @range(0,50)
    amount: float = 0.3; @range(0,1) // how far it swings, as a fraction of `base`
    rate: float = 3; @range(0,30) // how fast
    seed: u32 = 1;
}

update :: (flicker: *Flicker, entity: Entity, game: *Game, dt: float) {
    light := get(*game.world, entity, Light);
    if !light return;

    if !flicker_ready {
        flicker_noise = make_noise(7);
        flicker_ready = true;
    }

    // Two octaves: a slow sway and a quick shimmer. The seed picks where on the noise this light reads.
    t := cast(float) game.time.time * flicker.rate;
    at := cast(float) flicker.seed * 31.7;
    sway := gradient_noise(*flicker_noise, Vec2.{ t, at }) + gradient_noise(*flicker_noise, Vec2.{ t * 3.1, at }) * 0.5;

    light.intensity = flicker.base * (1 + sway * flicker.amount);
}

#scope_file

#import "Extensions/Noise";

flicker_noise: Noise;
flicker_ready: bool;
