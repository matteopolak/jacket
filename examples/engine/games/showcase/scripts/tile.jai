// Gives a sprite a pixel-art picture painted in code: sixteen by sixteen pixels, kept sharp with
// nearest-neighbour sampling. The textures are made once and shared. A Tile runs in the scene view
// too (@Edit_Mode), so the level shows while editing.
Tile_Kind :: enum u8 {
    GRASS;
    DIRT;
    BRICK;
    CRATE;
    COIN;
    HERO;
    BALL;
}

Tile :: struct @Script @Edit_Mode {
    kind: Tile_Kind;
}

update :: (tile: *Tile, entity: Entity, game: *Game, dt: float) {
    sprite := get(*game.world, entity, Sprite);
    if !sprite || is_valid(sprite.texture) return;

    name := tprint("tile %", tile.kind);
    texture := find(*game.assets.textures, name);

    if !is_valid(texture) texture = add_texture(*game.assets, paint_tile(tile.kind), name);

    sprite.texture = texture;
}

#scope_file

TILE_SIZE :: 16;

// Draws one tile. `grain` varies a colour a little from pixel to pixel so flat areas have texture.
paint_tile :: (kind: Tile_Kind) -> Texture {
    texture: Texture;
    texture.width = TILE_SIZE;
    texture.height = TILE_SIZE;
    texture.mipmaps = false;
    texture.repeat = false;
    texture.nearest = true;
    array_resize(*texture.pixels, TILE_SIZE * TILE_SIZE * 4);

    for y: 0..TILE_SIZE - 1 for x : 0..TILE_SIZE - 1 {
        c := tile_pixel(kind, x, y);
        at := texture.pixels.data + (y * TILE_SIZE + x) * 4;

        at[0] = c[0];
        at[1] = c[1];
        at[2] = c[2];
        at[3] = c[3];
    }

    return texture;
}

grain :: (x: s64, y: s64, base: [3] u8, spread: s64) -> [4] u8 {
    h := cast(u32) x * 374761393 + cast(u32) y * 668265263;
    h = (h ^ (h >> 13)) * 1274126177;
    shift := cast(s64) ((h >> 16) % cast(u32) (spread * 2 + 1)) - spread;

    return rgba8(cast(u8) clamp(cast(s64) base[0] + shift, 0, 255), cast(u8) clamp(cast(s64) base[1] + shift, 0, 255),
                 cast(u8) clamp(cast(s64) base[2] + shift, 0, 255));
}

// The colour at one pixel; y counts down from the top of the picture.
tile_pixel :: (kind: Tile_Kind, x: s64, y: s64) -> [4] u8 {
    clear := rgba8(0, 0, 0, 0);
    dx := cast(float) x - 7.5;
    dy := cast(float) y - 7.5;

    if kind == {
        case .GRASS;
            if y < 4 return grain(x, y, .[70, 160, 60], 14);

            return grain(x, y, .[120, 82, 48], 10);
        case .DIRT;
            return grain(x, y, .[120, 82, 48], 12);
        case .BRICK;
            // Mortar every fourth row, and a vertical joint that shifts on alternate courses.
            if y % 4 == 3 || (x + (y / 4) * 4) % 8 == 7 return grain(x, y, .[185, 180, 170], 6);

            return grain(x, y, .[165, 70, 55], 10);
        case .CRATE;
            if x == 0 || y == 0 || x == 15 || y == 15 || x == y || x + y == 15 return grain(x, y, .[90, 58, 28], 6);

            return grain(x, y, .[190, 140, 70], 10);
        case .COIN;
            d := dx * dx + dy * dy;
            if d > 36 return clear;
            if d > 25 return rgba8(190, 140, 20);

            return ifx x < 7 && y < 8 then rgba8(255, 240, 120) else rgba8(250, 205, 40);
        case .BALL;
            d := dx * dx + dy * dy;
            if d > 49 return clear;

            return ifx dx < -1 && dy < -1 && d < 30 then rgba8(255, 150, 130) else grain(x, y, .[215, 60, 50], 6);
        case .HERO;
            if x < 3 || x > 12 || y < 1 return clear;
            if (x == 5 || x == 10) && (y == 4 || y == 5) return rgba8(255, 255, 255);
            if y < 3 return rgba8(40, 60, 140);

            return grain(x, y, .[60, 110, 220], 8);
    }

    return clear;
}
