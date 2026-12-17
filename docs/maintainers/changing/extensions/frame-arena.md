# Changing Frame_Arena

Notes for changing the code behind [Frame_Arena](../../../extensions/frame-arena.md).

- Alignment and bump logic are in `allocate` in `module.jai`. Keep the overflow-safe comparison (`size > capacity - start`).
- For a deeper history of three or more frames, generalize `Double_Frame_Arena.arenas` and `current_index`. `previous` and `owns` assume two.
- The module depends on `Basic`. `jacket bench --path stdlib/Extensions/Frame_Arena` runs its benchmark.
