// The implementations of the stb headers the `stb` recipe binds. stb_truetype packs with stb_rect_pack, so
// that comes first.
#define STB_RECT_PACK_IMPLEMENTATION
#define STB_TRUETYPE_IMPLEMENTATION
#define STB_PERLIN_IMPLEMENTATION
#define STB_DXT_IMPLEMENTATION
#define STB_DIVIDE_IMPLEMENTATION
#define STB_C_LEXER_IMPLEMENTATION
#define STB_INCLUDE_IMPLEMENTATION
#define STB_HEXWAVE_IMPLEMENTATION
#define STB_HERRINGBONE_WANG_TILE_IMPLEMENTATION

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "stb_rect_pack.h"
#include "stb_truetype.h"
#include "stb_perlin.h"
#include "stb_dxt.h"
#include "stb_divide.h"
#include "stb_c_lexer.h"
#include "stb_include.h"
#include "stb_hexwave.h"
#include "stb_herringbone_wang_tile.h"
