# Splitting checking from lowering (plan)

A proposal, not built. The trial next to this file converts one kind of expression.

## Goal

`check(body)` builds a typed tree and emits nothing. `lower(tree)` emits IR, takes the type table
read only, and cannot fail. Code export, the editor and the lints read the same tree.

## What the tree holds

Typed nodes in one vector per frame, children by index. Checking returns the node it made beside
its `Operand`, which no longer holds an IR value. Lowering walks the nodes, so it looks nothing up
by `AstId`; a reader that starts from syntax builds that index when it first asks.

- **Conversions:** a `Convert` node over its child, with the kind of conversion decided. Checking
  already classifies a conversion apart from emitting it (`convert/classify.rs` and
  `convert/coerce.rs`, `wrap.rs`).
- **Constants:** a node with the value. A folded expression keeps its operands as children and
  the value on top: export sees what was written, lowering emits the constant.
- **`defer`:** one node where it is written, checked once with the names visible there. Lowering
  keeps the stack and emits the body at every exit. Today the body is checked again at each exit
  (`emit_defers`), so this changes how often a `#run` inside one runs.
- **Dead branches:** the node holds both branches and which one runs. Lowering skips the other.
- **Polymorphic procedures:** one tree per instance, as now.
- **Macros and `#insert`:** an expansion is a child block of the caller's tree. Backticked names
  refer to the caller's locals, and a macro's `return` to the end of its block.

## Readers

- **Export** reads nodes instead of walking syntax beside side tables.
- **Editor and `meaning`** ask by file and span through an index over the nodes.
- **Lints:** the lifetime events are places in the IR, so lowering keeps writing them.
- **Module cache:** keeps what it keeps now, the lowered function and the effects of making it.
  A hit skips checking and lowering; the tree is not stored, and the split saves the cache nothing.

A body's tree is dropped after lowering unless something reads trees, so a normal build holds one
body's tree at a time.

## Steps that keep `next` working

1. One kind at a time, split into "decide" and "emit the decision", still in one pass and with
   nothing stored: binary and unary operators, conversions, places and members, calls, literals,
   then statements, control flow and `defer`. This costs nothing at run time.
2. Make checking build nodes and run lowering after the body, in one change. Every emitting
   function already takes only a decision and the values of its children.
3. Type dead branches, delete `type_only`, land the fuzzer.
4. Move `meaning`, the editor and the lints onto the tree.

## Risks

- Size: `sema` is about 100,000 lines, with about 700 places that emit IR.
- Checking that reads the IR it just emitted (is the block finished, is this value a constant,
  spilled temporaries) has to keep that fact itself.
- Dead branches are not checked today: `if false { x: int = "a"; }` compiles. Checking them must
  neither report errors nor have effects (instances, `#run`, queued bodies), or programs that
  build now stop building.
- Errors may come in another order.
- A tree stored for every body costs time and memory. The trial measures one kind.

## The trial

Built-in operators on two scalars go through `Compiler::decide`, which leaves an `Operation` in
the typed tree, and `Compiler::lower`, which emits it; the old `emit_binary` is gone. Strings, wide
numbers, pointer arithmetic, overloads and compound assignment are as before. Checking and
lowering still run in one pass, and conversions still emit while checking.

Against the same commit without it, over the 56 corpus projects that check: instructions +0.41%,
allocations +0.36%, allocated bytes +0.49%. That is the cost of storing one kind of node in a
hash map for every body, in builds that read none of it.
