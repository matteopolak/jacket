# Changing UI

Notes for changing the code behind [UI](../../../extensions/ui.md).

- New widget: call `widget(kind, role, style)`, or `begin_container` and `end_container`. Set what it needs on the node (`pointer`, `focusable`, `text`, `paint`, `on_click`, `on_input`). A `.LEAF` node's `paint` and `measure` procs run under a tracker, so any signal they `get` repaints or re-measures that node alone.
- Node style defaults live in `Theme` (`theme.jai`). Layout is in `layout.jai`, text in `text.jai`, text editing in `text_edit.jai` and rendering in `render.jai`.
- New draw primitive: add a `Draw_Kind`, a case in `encode`, and the shader in `render.jai`.
- A focusable widget that ends layout with zero size is reported once as a warning naming its role and label. `#import "Extensions/UI"(DEBUG_WARNINGS = false)` turns it off.
- Text layout changes must keep width, byte offsets, hit testing and drawing in step. Test them with a real font; synthetic metrics have no kerning.
- Gotchas:
  - A widget's own rectangle is final only after the frame that laid it out.
  - A `for_expansion` container inside a `for` named `it` needs a different loop name.
  - A string a node keeps must outlive the frame that set it. `set_text` copies it.
  - Read signals with `get` only inside a binding, a memo, an effect or a leaf `paint` or `measure`. A `get` in `build` reads once and tracks nothing.
  - The display list is in points, and the renderer multiplies by `ui.text.scale`.
