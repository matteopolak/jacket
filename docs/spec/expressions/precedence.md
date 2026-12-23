# Operator precedence

Which binary operator takes its operands before which, for each pair that public code shows.

## Grouping

| Binds tighter | Binds looser | Shown by |
| --- | --- | --- |
| `/` | `-` |[1] |
| `&` | `==` |[2][3] |
| `<<` | `+` |[4][5] |
| `*` | `-` |[6] |
| `&` | `!=` |[7] |
| `<` | `\|\|` |[8] |
| `>` | `\|\|` |[8] |
| `>=` | `&&` |[9] |
| `<` | `&&` |[9] |
| `&&` | `\|\|` |[10] |

[1]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:84
[2]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:19
[3]: @52gearsent-svg/focus modules/File_Async/io_uring.jai:438
[4]: @44434241/editool main.jai:823
[5]: @gmoshkin/log_viewer main.jai:3930
[6]: @ivo-balbaert/the_way_to_jai examples/35/raylib/extras/sprite.jai:34
[7]: @wz-wahffle/gba source/cpu-mmu.jai:780
[8]: @ivo-balbaert/the_way_to_jai examples/51/51.1_game_of_life.jai:28
[9]: @ivo-balbaert/the_way_to_jai examples/51/51.2_game_of_life_gui.jai:237
[10]: @52gearsent-svg/focus src/langs/common.jai:60
