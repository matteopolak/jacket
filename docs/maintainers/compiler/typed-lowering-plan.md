# Splitting checking from lowering (plan)

A working document, kept on a `tmp/` branch. Step 1 is done; step 2 is being built.

## Goal

`check(body)` builds a typed tree and emits nothing. `lower(tree)` emits IR, takes the type table
read only, and cannot fail. Code export, the editor and the lints read the same tree.

## What the tree holds

Typed nodes in one vector per frame, children by index. Checking returns the node it made beside
its `Operand`, which no longer holds an IR value. Lowering walks the nodes, so it looks nothing up
by `AstId`; a reader that starts from syntax builds that index when it first asks.

- **Conversions:** held by the parent, one entry per converted operand, in a list of the frame
  keyed by the child's node. Binary operators, calls, assignments, returns and literals all use
  it, and an operand with no conversion costs nothing. One accessor answers an operand's type
  before and after. A node over the child would not fit: a parent converts after checking all of
  its operands, and a finished child has its next sibling behind it.
- **Constants:** a node with the value. A folded expression keeps its operands as children and
  the value on top: export sees what was written, lowering emits the constant.
- **`defer`:** one node, checked once with the names visible where it is written, at its first
  exit so that errors keep their order; one with no reachable exit is still checked. Lowering
  keeps the stack and emits the body at every exit. Today the body is checked again at each exit
  (`emit_defers`), so a `#run` inside one runs once per exit; checked once, it runs once per
  `#run` written.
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

1. Done, for the kinds whose code comes after all of their operands: built-in binary operators,
   unary operators and condition tests, implicit conversions, the range check of a checked cast,
   and indexing. Each is a decision followed by its emission, with nothing stored.
2. Make checking build nodes and run lowering after the body. This lands as one change; on the
   branch it is commits that each compile and pass the tests. While any construct still emits as
   it is checked, a converted one is lowered at once, or its code would come after its later
   sibling's. One function does that, and it is gone when the step lands. A construct with code
   between its children is lowered around a "lower child" step, which for now checks the child.
3. Type dead branches, delete `type_only`, land the fuzzer.
4. Move `meaning`, the editor and the lints onto the tree.

### What step 1 could not split

One pass checks a child where its code goes, so a construct that emits anything between two of
its children cannot be separated from their checking until they are stored. These move in step 2:

- `if`, `while`, `for`, `switch`, `break`, `continue`, `return` and `defer`;
- `&&`, `||` and `ifx`;
- calls, whose conversions and default arguments are checked between the instructions;
- struct and array literals;
- macro and `#insert` expansions.

They hold most of the places that emit IR. Pointer arithmetic, masking, string comparison, wide
numbers, boxing, casts between representations and compound assignment were left as they are:
they mostly check before they emit, and gain nothing from a decision type before the switch.

### Lowering cannot fail

Reading an operand returns `Result` today, because an operand can be a module, a library, an
overload set or nothing. Checking turns an operand into one that lowering can receive (a value, a
place or a constant whose type is settled) and reports the others; lowering takes that type, so
reading it has no error to return.

## Risks

- Size: `sema` is about 100,000 lines, with about 700 places that emit IR.
- Checking that reads the IR it just emitted (is the block finished, is this value a constant,
  spilled temporaries) has to keep that fact itself.
- Dead branches are not checked today: `if false { x: int = "a"; }` compiles. Checking them must
  neither report errors nor have effects (instances, `#run`, queued bodies), or programs that
  build now stop building.
- Errors may come in another order.
- A tree stored for every body costs time and memory. The trial measures one kind.
