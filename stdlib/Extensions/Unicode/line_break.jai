// Line breaking (UAX #14, Unicode 17): where a line may end, without tailoring. `next_segment` with
// `.LINE` yields the text between two break opportunities, and `Segment_Iterator.mandatory` says
// whether it ends at a hard line break.

#scope_module

// One character with the marks it carries (rule LB9), as the rules see it.
Line_Unit :: struct {
    class: Line_Class;
    east_asian: bool; // East_Asian_Width F, W or H
    initial: bool; // general category Pi
    final: bool; // general category Pf
    pictographic_unassigned: bool;
    dotted_circle: bool; // U+25CC, which stands for a missing base in Brahmic scripts
    ends_with_zwj: bool;
}

// What a line break decision needs to remember of the text before it.
Line_State :: struct {
    units: int; // units read so far
    previous: Line_Unit;
    before_previous: Line_Unit;
    last_solid: Line_Unit; // the last unit that is not a space
    before_solid: Line_Unit; // the unit right before `last_solid`
    before_solid_is_start: bool; // `last_solid` was the first unit
    regional: int; // regional indicators in a row, ending at `previous`
    number: Number_Run;
}

// Where `previous` stands in `NU (SY | IS)* (CL | CP)?`, for rules LB25.
Number_Run :: enum u8 {
    NONE;
    DIGITS; // NU (SY | IS)*
    CLOSED; // NU (SY | IS)* (CL | CP)
}

layout_property :: inline (cp: u32) -> u16 {
    return layout_values[cast(int) layout_index[cp >> 8] * 256 + (cp & 255)];
}

line_class_of :: inline (p: u16) -> Line_Class {
    return cast(Line_Class) (p & 63);
}

// The unit that starts at `offset`: a character and, unless it is a break or a space, the combining marks
// and joiners after it (LB9). A lone mark is a letter (LB10). False on invalid UTF-8.
read_line_unit :: (text: string, offset: int) -> Line_Unit, size: int, bool {
    cp, size, valid := decode(text, offset);
    if !valid return .{}, 0, false;

    p := layout_property(cp);
    unit := Line_Unit.{
        class = line_class_of(p),
        east_asian = (p & (1 << 6)) != 0,
        initial = (p & (1 << 7)) != 0,
        final = (p & (1 << 8)) != 0,
        pictographic_unassigned = (p & (1 << 9)) != 0,
        dotted_circle = cp == 0x25CC,
        ends_with_zwj = cp == 0x200D,
    };

    // A mark with no base takes the marks after it (LB9), then is a letter (LB10).
    if unit.class == .CM || unit.class == .ZWJ unit.class = .AL;

    if unit.class == .BK || unit.class == .CR || unit.class == .LF || unit.class == .NL || unit.class == .SP || unit.class == .ZW return unit, size, true;

    total := size;

    while offset + total < text.count {
        next, next_size, next_valid := decode(text, offset + total);
        if !next_valid break;

        c := line_class_of(layout_property(next));
        if c != .CM && c != .ZWJ break;

        unit.ends_with_zwj = c == .ZWJ;
        total += next_size;
    }

    return unit, total, true;
}

hard_break :: (c: Line_Class) -> bool {
    return c == .BK || c == .CR || c == .LF || c == .NL;
}

letter :: (c: Line_Class) -> bool {
    return c == .AL || c == .HL;
}

hangul :: (c: Line_Class) -> bool {
    return c == .JL || c == .JV || c == .JT || c == .H2 || c == .H3;
}

aksara :: (u: Line_Unit) -> bool {
    return u.class == .AK || u.class == .AS || u.dotted_circle;
}

// What one group of rules decides about a break: nothing yet, no break, or a break.
Line_Rule :: enum u8 {
    UNDECIDED;
    JOIN;
    BREAK;
}

// The view of the text around one break that the rules read.
Line_Context :: struct {
    a: Line_Unit; // The unit before the break.
    b: Line_Unit; // The unit after the break.
    before: Line_Unit; // The unit before `a`.
    has_before: bool;
    next: Line_Unit; // The unit after `b`.
    has_next: bool;
    ahead: [] Line_Unit; // `next` and the unit after it.
}

// LB4 to LB8a: hard breaks, spaces and zero width characters.
hard_rules :: (state: *Line_State, using c: Line_Context, mandatory: *bool) -> Line_Rule {
    if a.class == .CR && b.class == .LF return .JOIN;

    if hard_break(a.class) {
        mandatory.* = true;
        return .BREAK;
    }

    if hard_break(b.class) || b.class == .SP || b.class == .ZW return .JOIN;

    // LB8: ZW SP* ÷, then LB8a: ZWJ ×.
    if state.last_solid.class == .ZW && state.units > 0 return .BREAK;
    if a.ends_with_zwj return .JOIN;

    return .UNDECIDED;
}

// LB11 to LB14: glue, closing punctuation and opening punctuation.
glue_rules :: (state: *Line_State, using c: Line_Context) -> Line_Rule {
    if b.class == .WJ || a.class == .WJ || a.class == .GL return .JOIN;
    if b.class == .GL && a.class != .SP && a.class != .BA && a.class != .HY && a.class != .HH return .JOIN;
    if b.class == .EX || b.class == .CL || b.class == .CP || b.class == .SY return .JOIN;

    // LB14: OP SP* ×.
    if state.last_solid.class == .OP return .JOIN;

    return .UNDECIDED;
}

// LB15a to LB18: quotation marks in context, infix separators, and spaces.
quote_rules :: (state: *Line_State, using c: Line_Context) -> Line_Rule {
    solid := state.last_solid.class;

    // LB15a: an opening quotation mark after the start of a line or an opening context.
    if solid == .QU && state.last_solid.initial {
        p := state.before_solid.class;
        if state.before_solid_is_start || hard_break(p) || p == .OP || p == .QU || p == .GL || p == .SP || p == .ZW return .JOIN;
    }

    // LB15b: a closing quotation mark before the end of a line or a closing context.
    if b.class == .QU && b.final {
        if !has_next return .JOIN;
        n := next.class;
        if n == .SP || n == .GL || n == .WJ || n == .CL || n == .QU || n == .CP || n == .EX || n == .IS || n == .SY || hard_break(n) || n == .ZW return .JOIN;
    }

    // LB15c, LB15d.
    if a.class == .SP && b.class == .IS && has_next && next.class == .NU return .BREAK;
    if b.class == .IS return .JOIN;

    // LB16, LB17.
    if (solid == .CL || solid == .CP) && b.class == .NS return .JOIN;
    if solid == .B2 && b.class == .B2 return .JOIN;

    // LB18.
    if a.class == .SP return .BREAK;

    return .UNDECIDED;
}

// LB19 to LB21b: ambiguous quotation marks, contingent breaks and hyphens.
hyphen_rules :: (using c: Line_Context) -> Line_Rule {
    if b.class == .QU && (!b.initial || !a.east_asian || !has_next || !next.east_asian) return .JOIN;
    if a.class == .QU && (!a.final || !b.east_asian || !has_before || !before.east_asian) return .JOIN;

    // LB20, LB20a.
    if b.class == .CB || a.class == .CB return .BREAK;

    if (a.class == .HY || a.class == .HH) && letter(b.class) {
        p := before.class;
        if !has_before || hard_break(p) || p == .SP || p == .ZW || p == .CB || p == .GL return .JOIN;
    }

    // LB21, LB21a, LB21b.
    if b.class == .BA || b.class == .HH || b.class == .HY || b.class == .NS || a.class == .BB return .JOIN;
    if has_before && before.class == .HL && (a.class == .HY || a.class == .HH) && b.class != .HL return .JOIN;
    if a.class == .SY && b.class == .HL return .JOIN;

    return .UNDECIDED;
}

// LB22 to LB25: inseparables, letters next to digits, and numbers.
number_rules :: (state: *Line_State, using c: Line_Context) -> Line_Rule {
    x := a.class;
    y := b.class;

    if y == .IN return .JOIN;
    if letter(x) && y == .NU || x == .NU && letter(y) return .JOIN;
    if x == .PR && (y == .ID || y == .EB || y == .EM) return .JOIN;
    if (x == .ID || x == .EB || x == .EM) && y == .PO return .JOIN;
    if (x == .PR || x == .PO) && letter(y) || letter(x) && (y == .PR || y == .PO) return .JOIN;

    // LB25: numbers.
    if (y == .PO || y == .PR) && state.number != .NONE return .JOIN;

    if x == .PO || x == .PR {
        if y == .NU return .JOIN;
        if y == .OP && has_next && next.class == .NU return .JOIN;
        if y == .OP && ahead.count > 1 && next.class == .IS && ahead[1].class == .NU return .JOIN;
    }

    if (x == .HY || x == .IS) && y == .NU return .JOIN;
    if y == .NU && state.number == .DIGITS return .JOIN;

    return .UNDECIDED;
}

// LB26 to LB28a: Korean syllables, letters, and the orthographic syllables of Brahmic scripts.
syllable_rules :: (using c: Line_Context) -> Line_Rule {
    x := a.class;
    y := b.class;

    if x == .JL && (y == .JL || y == .JV || y == .H2 || y == .H3) return .JOIN;
    if (x == .JV || x == .H2) && (y == .JV || y == .JT) return .JOIN;
    if (x == .JT || x == .H3) && y == .JT return .JOIN;
    if hangul(x) && y == .PO || x == .PR && hangul(y) return .JOIN;

    if letter(x) && letter(y) return .JOIN;
    if x == .AP && aksara(b) return .JOIN;
    if aksara(a) && (y == .VF || y == .VI) return .JOIN;
    if x == .VI && has_before && aksara(before) && (y == .AK || b.dotted_circle) return .JOIN;
    if aksara(a) && aksara(b) && has_next && next.class == .VF return .JOIN;

    return .UNDECIDED;
}

// LB29 to LB31: letters around punctuation, regional indicators and emoji modifiers.
pair_rules :: (state: *Line_State, using c: Line_Context) -> bool {
    x := a.class;
    y := b.class;

    if x == .IS && letter(y) return true;
    if (letter(x) || x == .NU) && y == .OP && !b.east_asian return true;
    if x == .CP && !a.east_asian && (letter(y) || y == .NU) return true;

    // LB30a: regional indicators pair up.
    if x == .RI && y == .RI return state.regional % 2 == 1;

    // LB30b.
    if y == .EM && (x == .EB || a.pictographic_unassigned) return true;

    // LB31.
    return false;
}

// Whether a line may not break between `state.previous` and `current`. `ahead` holds the units after
// `current`, up to two of them. `mandatory` is set when the break must be taken.
line_joins :: (state: *Line_State, current: Line_Unit, ahead: [] Line_Unit, mandatory: *bool) -> bool {
    c: Line_Context;
    c.a = state.previous;
    c.b = current;
    c.before = state.before_previous;
    c.has_before = state.units >= 2;
    c.has_next = ahead.count > 0;
    if c.has_next c.next = ahead[0];

    c.ahead = ahead;

    decided := hard_rules(state, c, mandatory);
    if decided == .UNDECIDED decided = glue_rules(state, c);
    if decided == .UNDECIDED decided = quote_rules(state, c);
    if decided == .UNDECIDED decided = hyphen_rules(c);
    if decided == .UNDECIDED decided = number_rules(state, c);
    if decided == .UNDECIDED decided = syllable_rules(c);
    if decided == .UNDECIDED return pair_rules(state, c);

    return decided == .JOIN;
}

// Records `unit` as the one now before the next decision.
push_line_unit :: (state: *Line_State, unit: Line_Unit) {
    c := unit.class;

    if c == .NU {
        state.number = .DIGITS;
    } else if (c == .SY || c == .IS) && state.number == .DIGITS {
        state.number = .DIGITS;
    } else if (c == .CL || c == .CP) && state.number == .DIGITS {
        state.number = .CLOSED;
    } else {
        state.number = .NONE;
    }

    if c == .RI state.regional += 1;
    else state.regional = 0;

    if c != .SP {
        state.before_solid = state.previous;
        state.before_solid_is_start = state.units == 0;
        state.last_solid = unit;
    }

    state.before_previous = state.previous;
    state.previous = unit;
    state.units += 1;
}

// `next_segment` for `.LINE`: reads units up to the next break opportunity.
next_line :: (iter: *Segment_Iterator) -> start: int, end: int, more: bool {
    start := iter.offset;

    iter.mandatory = false;

    while iter.offset < iter.text.count {
        unit, size, valid := read_line_unit(iter.text, iter.offset);
        if !valid {
            iter.error = .{ .INVALID_UTF8, "invalid UTF-8", iter.offset };
            return start, iter.offset, false;
        }

        if iter.offset > start {
            ahead: [2] Line_Unit;
            count := 0;
            at := iter.offset + size;

            while count < 2 && at < iter.text.count {
                next, next_size, next_valid := read_line_unit(iter.text, at);
                if !next_valid break;

                ahead[count] = next;
                count += 1;
                at += next_size;
            }

            if !line_joins(*iter.line, unit, array_view(ahead, 0, count), *iter.mandatory) return start, iter.offset, true;
        }

        push_line_unit(*iter.line, unit);
        iter.offset += size;
    }

    // The end of the text is a break; after a newline it is a hard one.
    iter.mandatory = iter.line.units > 0 && hard_break(iter.line.previous.class);

    return start, iter.offset, true;
}
