#!/usr/bin/env python3
"""Random programs built from independent feature blocks, for differential testing.

Usage: tools/differential/jaigen_features.py SEED [--only NAME[,NAME]] [--list] [--out FILE]

tools/differential/jaigen.py generates mixed scalar statements; this generates the language features it does
not: structs and unions passed by value, procedure pointers, nested polymorphs, macros, `for_expansion`,
`using`, enums, `Any`, varargs, narrow integers, float corner cases, context changes, `defer`, threads, big
frames, wide switches, multiple returns and arrays. A program is a list of blocks, each with its own
declarations and a `run_NAME` procedure that `main` calls, so a difference is reduced by keeping one block
(`--only`). `tools/differential/jaic_diff.py features:SEED:COUNT` runs them on every backend.

Only behaviour docs/spec describes is generated, and nothing depends on an address, on uninitialized memory
or on argument evaluation order: integers wrap at their width, divisors are never 0 or -1, checked casts only
see values that fit, and a NaN is printed only as "nan".
"""

import argparse
import random
import sys

INT_TYPES = ["s8", "s16", "s32", "s64", "u8", "u16", "u32", "u64"]
FLOAT_TYPES = ["float32", "float64"]
SCALARS = INT_TYPES + FLOAT_TYPES + ["bool"]
BITS = {"s8": 8, "s16": 16, "s32": 32, "s64": 64, "u8": 8, "u16": 16, "u32": 32, "u64": 64}


class Block:
    """One feature instance: top-level declarations and the statements of its `run_` procedure."""

    def __init__(self, gen, name):
        self.g, self.name = gen, name
        self.decls = []
        self.body = []

    def decl(self, text):
        self.decls.append(text)

    def line(self, text):
        self.body.append(text)


class Gen:
    def __init__(self, seed):
        self.seed = seed
        self.r = random.Random(seed * 1000003 + 7)
        self.n = 0

    def fresh(self, prefix):
        self.n += 1
        return f"{prefix}{self.n}"

    def pick(self, seq):
        return self.r.choice(list(seq))

    def chance(self, p):
        return self.r.random() < p

    def int_value(self, t):
        bits = BITS[t]
        signed = t[0] == "s"
        lo, hi = (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed else (0, (1 << bits) - 1)
        k = self.r.random()
        if k < 0.3:
            v = self.r.randint(max(lo, -10), min(hi, 100))
        elif k < 0.6:
            v = self.pick([lo, hi, hi - 1, lo + 1, 0, 1])
        else:
            v = self.r.randint(lo, hi)
        if v == -(1 << 63):
            return "(cast(s64) -9223372036854775807 - 1)"
        return f"(cast({t}) {v})" if v >= 0 else f"(cast({t}) ({v}))"

    def float_value(self, t):
        return f"(cast({t}) {self.r.randint(-100000, 100000) / self.pick([1, 4, 16, 100])})"

    def value(self, t):
        if t in BITS:
            return self.int_value(t)
        if t in FLOAT_TYPES:
            return self.float_value(t)
        if t == "bool":
            return self.pick(["true", "false"])
        if t == "string":
            return '"' + self.pick(["", "a", "hello", "0123456789abcdef", "wide world of strings"]) + '"'
        raise ValueError(t)


# ---- struct by value ------------------------------------------------------------------------------


class Struct:
    def __init__(self, name, fields):
        self.name, self.fields = name, fields  # [(name, type)]; type is a scalar, ("arr", t, n) or a Struct


def type_name(t):
    if isinstance(t, Struct):
        return t.name
    if isinstance(t, tuple):
        return f"[{t[2]}] {type_name(t[1])}"
    return t


def make_struct(b, depth=0, pool=()):
    g = b.g
    name = g.fresh("S")
    fields = []
    shape = g.pick(["floats", "doubles", "ints", "mixed", "mixed", "bytes", "big"])
    n = g.r.randint(1, 4) if shape != "big" else g.r.randint(5, 12)
    for i in range(n):
        if shape == "floats":
            t = "float32"
        elif shape == "doubles":
            t = "float64"
        elif shape == "ints":
            t = g.pick(INT_TYPES)
        elif shape == "bytes":
            t = g.pick(["u8", "s8", "bool", "u16"])
        else:
            t = g.pick(SCALARS)
        k = g.r.random()
        if k < 0.15:
            t = ("arr", t, g.r.randint(1, 4))
        elif k < 0.3 and pool and depth < 2:
            t = g.pick(pool)
        fields.append((f"f{i}", t))
    s = Struct(name, fields)
    b.decl(f"{name} :: struct {{\n" + "".join(f"    {f}: {type_name(t)};\n" for f, t in fields) + "}")
    return s


def leaves(t, path):
    """(path, scalar type) of every scalar in a value of type t."""
    if isinstance(t, Struct):
        for f, ft in t.fields:
            yield from leaves(ft, f"{path}.{f}")
    elif isinstance(t, tuple):
        for i in range(t[2]):
            yield from leaves(t[1], f"{path}[{i}]")
    else:
        yield path, t


def fill(b, var, t):
    return [f"{p} = {b.g.value(st)};" for p, st in leaves(t, var)]


def mutate(path, t, salt):
    if t == "bool":
        return f"{path} = !{path};"
    if t in FLOAT_TYPES:
        return f"{path} += {salt};"
    return f"{path} += cast({t}) {salt};"


def printer(b, s):
    """A procedure printing every scalar of a struct."""
    name = f"show_{s.name}"
    body = [f"{name} :: (label: string, v: {s.name}) {{", '    print("%:", label);']
    for p, t in leaves(s, "v"):
        if t in FLOAT_TYPES:
            body.append(f"    print(\" %\", formatFloat({p}, trailing_width = 6, zero_removal = .NO));")
        else:
            body.append(f'    print(" %", {p});')
    body.append('    print("\\n");')
    body.append("}")
    b.decl("\n".join(body))
    return name


def by_value(b):
    """Structs passed and returned by value, mixed with scalars, through direct and pointer calls."""
    g = b.g
    structs = []
    for _ in range(g.r.randint(1, 3)):
        structs.append(make_struct(b, pool=structs))
    shows = {s.name: printer(b, s) for s in structs}
    for i in range(g.r.randint(1, 3)):
        nparams = g.r.randint(1, 10)
        params = []
        for j in range(nparams):
            t = g.pick(structs + structs + SCALARS)
            params.append((f"a{j}", t))
        ret = g.pick(structs)
        pname = g.fresh("p")
        sig = ", ".join(f"{n}: {type_name(t)}" for n, t in params)
        body = [f"{pname} :: no_inline ({sig}) -> {ret.name} {{"]
        for n, t in params:
            if isinstance(t, Struct):
                ls = list(leaves(t, n))
                p, st = g.pick(ls)
                body.append(f"    {n}_c := {n};")
                body.append("    " + mutate(p.replace(n, f"{n}_c", 1), st, g.r.randint(1, 9)))
                body.append(f'    {shows[t.name]}("in {pname} {n}", {n}_c);')
            elif t in FLOAT_TYPES:
                body.append(f'    print("in {pname} {n} %\\n", {n});')
            else:
                body.append(f'    print("in {pname} {n} %\\n", {n});')
        same = [n for n, t in params if t is ret]
        body.append(f"    r: {ret.name};")
        for p, st in leaves(ret, "r"):
            body.append(f"    {p} = {g.value(st)};")
        if same and g.chance(0.6):
            body.append(f"    r = {g.pick(same)};")
            p, st = g.pick(list(leaves(ret, "r")))
            body.append("    " + mutate(p, st, g.r.randint(1, 9)))
        body.append("    return r;")
        body.append("}")
        b.decl("\n".join(body))
        args = []
        for j, (n, t) in enumerate(params):
            v = g.fresh("v")
            b.line(f"{v}: {type_name(t)};")
            if isinstance(t, Struct):
                for line in fill(b, v, t):
                    b.line(line)
            else:
                b.line(f"{v} = {g.value(t)};")
            args.append(v)
        rv = g.fresh("rv")
        if g.chance(0.4):
            fp = g.fresh("fp")
            b.line(f"{fp} := {pname};")
            b.line(f"{rv} := {fp}({', '.join(args)});")
        else:
            b.line(f"{rv} := {pname}({', '.join(args)});")
        b.line(f'{shows[ret.name]}("ret {pname}", {rv});')
        for (n, t), v in zip(params, args):
            if isinstance(t, Struct):
                b.line(f'{shows[t.name]}("after {pname}", {v});')
        # Passing a returned struct straight on.
        if ret in [t for _, t in params]:
            args2 = list(args)
            for j, (_, t) in enumerate(params):
                if t is ret:
                    args2[j] = f"{pname}({', '.join(args)})"
                    break
            rv2 = g.fresh("rv")
            b.line(f"{rv2} := {pname}({', '.join(args2)});")
            b.line(f'{shows[ret.name]}("nested {pname}", {rv2});')


def unions(b):
    g = b.g
    name = g.fresh("U")
    inner = make_struct(b)
    show = printer(b, inner)
    b.decl(f"{name} :: union {{\n    i: u64;\n    f: float64;\n    w: [4] u16;\n    s: {inner.name};\n    b: [16] u8;\n}}")
    pn = g.fresh("flip")
    b.decl(f"{pn} :: no_inline (u: {name}, k: u8) -> {name} {{\n    r := u;\n    r.b[k % 16] ^= 0xff;\n    return r;\n}}")
    u = g.fresh("u")
    b.line(f"{u}: {name};")
    b.line(f"for 0..15 {u}.b[it] = cast,trunc(u8)(it * {g.r.randint(1, 255)} + {g.r.randint(0, 255)});")
    for i in range(g.r.randint(1, 3)):
        b.line(f"{u} = {pn}({u}, {g.r.randint(0, 255)});")
        b.line(f'print("% % % % %\\n", {u}.i, {u}.w[0], {u}.w[3], {u}.b[7], {u}.b[15]);')
    v = g.fresh("v")
    b.line(f"{v}: {name};")
    b.line(f"{v}.i = {g.int_value('u64')};")
    b.line(f'print("% % %\\n", {v}.w[1], {v}.b[0], {v}.b[9]);')
    # A union holding the struct, written through one member and read through the bytes.
    b.line(f"{v} = .{{}};")
    for line in fill(b, f"{v}.s", inner):
        b.line(line)
    b.line(f'{show}("union struct", {v}.s);')


def proc_pointers(b):
    g = b.g
    t = g.pick(INT_TYPES)
    ops = ["a + b", "a - b", "a * b", "a & b", "a | b", "a ^ b", "a << (b & 7)", "a >> (b & 7)"]
    names = []
    for _ in range(g.r.randint(2, 6)):
        n = g.fresh("op")
        b.decl(f"{n} :: (a: {t}, b: {t}) -> {t} {{ return {g.pick(ops)}; }}")
        names.append(n)
    ap = g.fresh("apply")
    b.decl(f"{ap} :: no_inline (f: ({t}, {t}) -> {t}, a: {t}, b: {t}) -> {t} {{ return f(a, b); }}")
    get = g.fresh("get")
    b.decl(
        f"{get} :: (i: int) -> (({t}, {t}) -> {t}) {{\n    if i == {{\n"
        + "".join(f"        case {i}; return {n};\n" for i, n in enumerate(names))
        + "    }\n    return " + names[0] + ";\n}"
    )
    holder = g.fresh("Holder")
    b.decl(f"{holder} :: struct {{\n    f: ({t}, {t}) -> {t};\n    x: {t};\n}}")
    arr = g.fresh("fs")
    b.line(f"{arr} := .[{', '.join(names)}];")
    b.line(f"acc: {t} = {g.int_value(t)};")
    b.line(f"for {arr} acc = {ap}(it, acc, {g.int_value(t)});")
    b.line('print("%\\n", acc);')
    b.line(f"for 0..{len(names)} acc = {get}(it)(acc, {g.int_value(t)});")
    b.line('print("%\\n", acc);')
    b.line(f"h: {holder};")
    b.line(f"h.f = {arr}[{g.r.randint(0, len(names) - 1)}];")
    b.line(f"h.x = h.f(acc, {g.int_value(t)});")
    b.line(f'print("% %\\n", h.x, h.f == {names[0]});')
    b.line("hp := *h;")
    b.line(f'print("%\\n", hp.f(hp.x, {g.int_value(t)}));')
    lam = g.fresh("lam")
    b.line(f"{lam} := (x: {t}) -> {t} {{ return x + {g.int_value(t)}; }};")
    b.line(f'print("%\\n", {lam}(acc));')


def polymorphs(b):
    g = b.g
    box = g.fresh("Box")
    b.decl(f"{box} :: struct (T: Type, N: int) {{\n    v: [N] T;\n    n: int = N;\n}}")
    fill_ = g.fresh("box_fill")
    b.decl(f"{fill_} :: (b: *{box}($T, $N), x: T) {{ for i: 0..N - 1 b.v[i] = x + cast(T) i; }}")
    total = g.fresh("box_sum")
    b.decl(
        f"{total} :: (b: {box}($T, $N)) -> T {{\n    r: T;\n    for b.v r += it;\n    return r;\n}}"
    )
    outer = g.fresh("Outer")
    b.decl(f"{outer} :: struct (T: Type) {{\n    a: {box}(T, {g.r.randint(1, 5)});\n    b: {box}(T, {g.r.randint(1, 9)});\n}}")
    osum = g.fresh("outer_sum")
    b.decl(f"{osum} :: (o: *{outer}($T)) -> T {{ return {total}(o.a) - {total}(o.b); }}")
    for t in g.r.sample(INT_TYPES + FLOAT_TYPES, g.r.randint(2, 4)):
        o = g.fresh("o")
        b.line(f"{o}: {outer}({t});")
        b.line(f"{fill_}(*{o}.a, {g.value(t) if t in BITS else g.float_value(t)});")
        b.line(f"{fill_}(*{o}.b, {g.value(t) if t in BITS else g.float_value(t)});")
        if t in FLOAT_TYPES:
            b.line(f'print("% %\\n", formatFloat({osum}(*{o}), trailing_width = 4), {o}.b.n);')
        else:
            b.line(f'print("% %\\n", {osum}(*{o}), {o}.b.n);')
    count = g.fresh("count_of")
    b.decl(
        f"{count} :: (x: $T) -> int {{\n"
        "    #if is_constant(x) return 1;\n"
        "    #if T == string return x.count + 100;\n"
        "    else #if T == bool return 2;\n"
        "    else return size_of(T);\n}"
    )
    b.line(f'print("% % %\\n", {count}("{g.pick(["a", "bcd"])}"), {count}(true), {count}(cast(u16) 3));')
    baked = g.fresh("scaled")
    b.decl(f"{baked} :: (x: s64, $k: s64) -> s64 {{\n    #if k & 1 {{ return x * k + 1; }} else {{ return x - k; }}\n}}")
    b.line(f'print("% %\\n", {baked}({g.int_value("s64")}, {g.r.randint(1, 100) * 2}), {baked}({g.int_value("s64")}, {g.r.randint(1, 100) * 2 + 1}));')
    rec = g.fresh("rec_sum")
    b.decl(
        f"{rec} :: (x: [] $T, i: int) -> T {{\n    if i >= x.count return 0;\n    return x[i] + {rec}(x, i + 1);\n}}"
    )
    b.line(f"nums := s32.[{', '.join(str(g.r.randint(-100000, 100000)) for _ in range(g.r.randint(1, 8)))}];")
    b.line(f'print("%\\n", {rec}(nums, 0));')


def macros(b):
    g = b.g
    t = g.pick(INT_TYPES)
    add = g.fresh("madd")
    b.decl(f"{add} :: (x: {t}) #expand {{\n    `acc += x;\n}}")
    twice = g.fresh("twice")
    b.decl(f"{twice} :: (code: Code) #expand {{\n    #insert code;\n    #insert code;\n}}")
    loop = g.fresh("each_n")
    b.decl(
        f"{loop} :: ($n: int, body: Code) #expand {{\n    for i: 0..n - 1 {{\n        `it := i;\n        #insert body;\n    }}\n}}"
    )
    early = g.fresh("early")
    b.decl(f"{early} :: (x: {t}) #expand {{\n    if x & 1 `return x;\n}}")
    f = g.fresh("use_early")
    b.decl(
        f"{f} :: (x: {t}) -> {t} {{\n    defer print(\"leaving\\n\");\n    {early}(x);\n    print(\"not early\\n\");\n    return x + 1;\n}}"
    )
    nest = g.fresh("nest")
    b.decl(
        f"{nest} :: (x: {t}) -> {t} #expand {{\n    acc := x;\n    {add}(x);\n    {twice}(#code acc += cast({t}) 3);\n    return acc;\n}}"
    )
    dfr = g.fresh("dfr")
    b.decl(f"{dfr} :: (k: int) #expand {{\n    print(\"open %\\n\", k);\n    `defer print(\"close %\\n\", k);\n}}")
    b.line(f"acc: {t} = {g.int_value(t)};")
    b.line(f"{add}({g.int_value(t)});")
    b.line(f"{twice}(#code acc ^= {g.int_value(t)});")
    b.line(f'print("%\\n", {nest}({g.int_value(t)}));')
    b.line('print("%\\n", acc);')
    b.line(f"{loop}({g.r.randint(1, 6)}, #code {{ if it == 2 continue; acc += cast({t}) it; }});")
    b.line('print("%\\n", acc);')
    b.line(f'print("% %\\n", {f}({g.int_value(t)}), {f}({g.int_value(t)}));')
    b.line(f"{{ {dfr}(1); {dfr}(2); print(\"inside\\n\"); }}")
    b.line(f"for 0..2 {{ {dfr}(it); if it == 1 continue; print(\"body %\\n\", it); }}")
    cnt = g.fresh("cnt")
    b.decl(f"{cnt} :: ($$x: int) -> int #expand {{\n    #if is_constant(x) return x * 2;\n    else return x + 1;\n}}")
    b.line(f"k := {g.r.randint(1, 1000)};")
    b.line(f'print("% %\\n", {cnt}(k), {cnt}({g.r.randint(1, 1000)}));')


def for_expansion(b):
    g = b.g
    t = g.pick(INT_TYPES)
    lst = g.fresh("List")
    n = g.r.randint(1, 10)
    b.decl(f"{lst} :: struct {{\n    v: [{n}] {t};\n    count: int;\n}}")
    b.decl(
        f"for_expansion :: (list: *{lst}, body: Code, flags: For_Flags) #expand {{\n"
        "    i := 0;\n"
        "    while i < list.count {\n"
        "        index := ifx flags & .REVERSE then list.count - 1 - i else i;\n"
        "        #if flags & .POINTER {\n"
        "            `it := *list.v[index];\n"
        "        } else {\n"
        "            `it := list.v[index];\n"
        "        }\n"
        "        `it_index := index;\n"
        "        i += 1;\n"
        "        #insert (remove = {\n"
        "            for index..list.count - 2 list.v[it] = list.v[it + 1];\n"
        "            list.count -= 1;\n"
        "            i -= 1;\n"
        "        }) body;\n"
        "    }\n"
        "}"
    )
    lv = g.fresh("l")
    b.line(f"{lv}: {lst};")
    b.line(f"{lv}.count = {n};")
    b.line(f"for 0..{n - 1} {lv}.v[it] = cast,trunc({t}) (it * {g.r.randint(1, 50)} - {g.r.randint(0, 100)});")
    b.line(f'for {lv} print("% % ", it_index, it);')
    b.line('print("\\n");')
    b.line(f'for < {lv} print("% ", it);')
    b.line('print("\\n");')
    b.line(f"for * {lv} it.* += cast({t}) {g.r.randint(1, 9)};")
    b.line(f'for val, i: {lv} {{ if i == {g.r.randint(0, n)} continue; if i == {g.r.randint(0, n)} break; print("% ", val); }}')
    b.line('print("\\n");')
    b.line(f"for {lv} if it % 3 == 0 remove it;")
    b.line(f'print("% :", {lv}.count);')
    b.line(f'for {lv} print(" %", it);')
    b.line('print("\\n");')
    b.line(f'for a: {lv} for c: {lv} {{ if c == a continue a; print("%,% ", a, c); if a > {g.int_value(t)} break a; }}')
    b.line('print("\\n");')


def using_blocks(b):
    g = b.g
    base, mid, top = g.fresh("Base"), g.fresh("Mid"), g.fresh("Top")
    t = g.pick(INT_TYPES)
    ft = g.pick(FLOAT_TYPES)
    b.decl(f"{base} :: struct {{\n    id: {t};\n    weight: {ft};\n}}")
    b.decl(f"{mid} :: struct {{\n    tag: u8;\n    #as using base: {base};\n    k: s16;\n}}")
    b.decl(f"{top} :: struct {{\n    name: string;\n    using mid: {mid};\n    extra: [3] u8;\n}}")
    bump = g.fresh("bump")
    b.decl(f"{bump} :: (p: *{base}, by: {t}) {{ p.id += by; p.weight += 0.5; }}")
    peek = g.fresh("peek")
    b.decl(f"{peek} :: (x: {base}) -> {t} {{ return x.id; }}")
    byusing = g.fresh("byu")
    b.decl(f"{byusing} :: (using m: *{mid}) {{ k += 1; id += 1; tag ^= 5; }}")
    v = g.fresh("tv")
    b.line(f"{v}: {top};")
    b.line(f'{v}.name = "{g.pick(["n", "name"])}";')
    b.line(f"{v}.id = {g.int_value(t)};")
    b.line(f"{v}.weight = {g.float_value(ft)};")
    b.line(f"{v}.tag = {g.int_value('u8')};")
    b.line(f"{v}.k = {g.int_value('s16')};")
    b.line(f"{bump}(*{v}.mid, {g.int_value(t)});")
    b.line(f"{byusing}(*{v}.mid);")
    b.line(f"{bump}(*{v}.base, 1);")
    b.line(f'print("% % % % %\\n", {v}.id, formatFloat({v}.weight, trailing_width = 3), {v}.tag, {v}.k, {peek}({v}.mid));')
    b.line(f"{{ using {v}; print(\"% % %\\n\", name, id, k); k += 3; print(\"%\\n\", mid.k); }}")


def enums(b):
    g = b.g
    under = g.pick(["u8", "u16", "s32", "s64"])
    e = g.fresh("E")
    values = []
    cur = 0
    members = []
    for i in range(g.r.randint(2, 7)):
        if i == 0 and under[0] == "s":
            cur = g.r.randint(-5, 5)
            members.append(f"    V{i} :: {cur};")
        elif g.chance(0.3):
            cur += g.r.randint(1, 30)
            members.append(f"    V{i} :: {cur};")
        else:
            members.append(f"    V{i};")
        values.append(f"V{i}")
        cur += 1
    b.decl(f"{e} :: enum {under} {{\n" + "\n".join(members) + "\n}")
    fl = g.fresh("F")
    nflags = g.r.randint(2, 6)
    b.decl(f"{fl} :: enum_flags u{g.pick([8, 16, 32, 64])} {{\n" + "".join(f"    B{i};\n" for i in range(nflags)) + "}")
    sw = g.fresh("name_of")
    cases = "".join(f"        case .{v}; return {i};\n" for i, v in enumerate(values))
    b.decl(f"{sw} :: (e: {e}) -> int {{\n    if #complete e == {{\n{cases}    }}\n    return -1;\n}}")
    b.line(f'for enum_values_as_s64({e}) print("% ", it);')
    b.line('print("\\n");')
    b.line(f'for enum_names({e}) print("% % ; ", it, {sw}(cast({e}) enum_values_as_s64({e})[it_index]));')
    b.line('print("\\n");')
    for v in g.r.sample(values, min(3, len(values))):
        b.line(f'print("% %\\n", {e}.{v}, {sw}(.{v}));')
    b.line(f'print("%\\n", cast({e}) {g.r.randint(0, 100)});')
    f = g.fresh("fv")
    b.line(f"{f}: {fl} = .B0;")
    for _ in range(g.r.randint(1, 5)):
        op = g.pick(["|=", "&=", "^="])
        bits = " | ".join(f".B{g.r.randint(0, nflags - 1)}" for _ in range(g.r.randint(1, 2)))
        if op == "&=" and g.chance(0.5):
            b.line(f"{f} &= ~({fl}.B{g.r.randint(0, nflags - 1)});")
        else:
            b.line(f"{f} {op} {bits};")
        b.line(f'print("% % %\\n", {f}, cast(int) {f}, {f} & .B1);')
    b.line(f'if {f} & .B0 print("has B0\\n"); else print("no B0\\n");')


def anys(b):
    g = b.g
    s = make_struct(b)
    dump = g.fresh("dump")
    b.decl(
        f"{dump} :: (args: ..Any) {{\n"
        "    for args {\n"
        "        // A pointer's size differs between targets.\n"
        '        print("[% %]", it, it.type.type);\n'
        '        if it.type.type != .POINTER print(" %", it.type.runtime_size);\n'
        "        if it.type.type == {\n"
        "            case .INTEGER;\n"
        "                info := cast(*Type_Info_Integer) it.type;\n"
        '                print("(%)", info.signed);\n'
        "            case .STRUCT;\n"
        "                info := cast(*Type_Info_Struct) it.type;\n"
        '                for info.members print(" %:%", it.name, it.offset_in_bytes);\n'
        "            case .ARRAY;\n"
        "                info := cast(*Type_Info_Array) it.type;\n"
        '                print("(% %)", info.array_type, info.array_count);\n'
        "        }\n"
        "    }\n"
        '    print("\\n");\n'
        "}"
    )
    args = []
    for _ in range(g.r.randint(1, 8)):
        t = g.pick(SCALARS + ["string", "struct", "array", "pointer"])
        v = g.fresh("a")
        if t == "struct":
            b.line(f"{v}: {s.name};")
            for line in fill(b, v, s):
                b.line(line)
        elif t == "array":
            et = g.pick(INT_TYPES)
            b.line(f"{v} := {et}.[{', '.join(g.int_value(et) for _ in range(g.r.randint(1, 4)))}];")
        elif t == "pointer":
            b.line(f"{v}: *int = null;")
        else:
            b.line(f"{v}: {t} = {g.value(t)};")
        args.append(v)
    b.line(f"{dump}({', '.join(args)});")
    b.line(f'print("{" ".join("%" for _ in args)}\\n", {", ".join(args)});')
    fn = g.fresh("as_any")
    b.decl(f"{fn} :: no_inline (a: Any) -> Any {{ return a; }}")
    b.line(f"x: s64 = {g.int_value('s64')};")
    b.line(f"y := {fn}(x);")
    b.line("x += 1;")
    b.line('print("%\\n", y);')
    b.line('print("%\\n", sprint("% %", y, type_of(x)));')


def varargs(b):
    g = b.g
    s = make_struct(b)
    show = printer(b, s)
    st = g.fresh("vst")
    b.decl(
        f"{st} :: (head: int, rest: ..{s.name}) -> int {{\n"
        f'    print("% %\\n", head, rest.count);\n'
        f'    for rest {show}("va", it);\n'
        "    return rest.count;\n}"
    )
    vals = []
    for _ in range(g.r.randint(0, 4)):
        v = g.fresh("v")
        b.line(f"{v}: {s.name};")
        for line in fill(b, v, s):
            b.line(line)
        vals.append(v)
    b.line(f"{st}({', '.join([str(g.r.randint(0, 9))] + vals)});")
    if vals:
        a = g.fresh("arr")
        b.line(f"{a} := {s.name}.[{', '.join(vals)}];")
        b.line(f"{st}(1, ..{a});")
    for t in g.r.sample(INT_TYPES + FLOAT_TYPES + ["bool", "string"], 3):
        fn = g.fresh("vn")
        b.decl(f'{fn} :: (args: ..{t}) {{\n    print("%:", args.count);\n    for args print(" %", it);\n    print("\\n");\n}}')
        b.line(f"{fn}({', '.join(g.value(t) for _ in range(g.r.randint(0, 10)))});")
    mf = g.fresh("many")
    n = g.r.randint(9, 20)
    types = [g.pick(SCALARS) for _ in range(n)]
    b.decl(
        f"{mf} :: no_inline ({', '.join(f'p{i}: {t}' for i, t in enumerate(types))}) {{\n"
        f'    print("{" ".join("%" for _ in types)}\\n", {", ".join(f"p{i}" for i in range(n))});\n}}'
    )
    b.line(f"{mf}({', '.join(g.value(t) for t in types)});")


def narrow_ints(b):
    g = b.g
    for t in ["s8", "u8", g.pick(["s16", "u16"])]:
        fn = g.fresh("narrow")
        ops = ["a + b", "a - b", "a * b", "a & b", "a | b", "a ^ b", "~a", "a << (b & 7)", "a >> (b & 7)"]
        if t[0] == "s":
            ops += ["ifx b == 0 || b == -1 then a else a / b", "ifx b == 0 || b == -1 then a else a % b", "-a"]
        else:
            ops += ["ifx b == 0 then a else a / b", "ifx b == 0 then a else a % b"]
        picks = g.r.sample(ops, 4)
        cmps = g.r.sample(["<", "<=", ">", ">=", "==", "!="], 3)
        body = [f"{fn} :: no_inline (a: {t}, b: {t}) {{"]
        for i, op in enumerate(picks):
            body.append(f"    x{i}: {t} = {op};")
        body.append('    print("% % % %", x0, x1, x2, x3);')
        for c in cmps:
            body.append(f'    print(" %", a {c} b);')
        body.append('    print(" % % %\\n", cast(s64) x0, cast,no_check(u64) x1, cast(float64) x2);')
        body.append("}")
        b.decl("\n".join(body))
        for _ in range(3):
            b.line(f"{fn}({g.int_value(t)}, {g.int_value(t)});")
        acc = g.fresh("acc")
        b.line(f"{acc}: {t};")
        b.line(f"for 0..{g.r.randint(100, 3000)} {acc} += cast,trunc({t}) (it * {g.r.randint(1, 1000)});")
        b.line(f'print("%\\n", {acc});')
        b.line(f"arr_{acc}: [7] {t};")
        b.line(f"for 0..6 arr_{acc}[it] = cast,trunc({t}) (it * {g.r.randint(50, 200)});")
        b.line(f'print("%\\n", arr_{acc});')


def floats(b):
    g = b.g
    t = g.pick(FLOAT_TYPES)
    fn = g.fresh("fcase")
    b.decl(
        f"{fn} :: no_inline (a: {t}, b: {t}) {{\n"
        "    r := .[a + b, a - b, a * b, a / b, -a, -b];\n"
        "    for r print(\"% \", ifx it != it then \"nan\" else sprint(\"%\", formatFloat(it, trailing_width = 8, mode = .SCIENTIFIC)));\n"
        '    print("\\n% % % % % %\\n", a < b, a <= b, a > b, a >= b, a == b, a != b);\n'
        "    print(\"% %\\n\", ifx a < b then 1 else 2, ifx !(a < b) then 3 else 4);\n"
        '    if a print("a true\\n"); else print("a false\\n");\n'
        "}"
    )
    specials = [
        "0.0", "-0.0", "1.0", "-1.0", "0h7FF0_0000_0000_0000", "0hFFF0_0000_0000_0000", "0h7FF8_0000_0000_0000",
        "1.0e308", "5.0e-324", "1.1754944e-38", "3.4028235e38", "16777216.0", "16777217.0", "9007199254740993.0",
        "0.1", "1.0e30", "-1.5", "2.5", "1.0e-45",
    ]
    for _ in range(g.r.randint(3, 8)):
        x, y = g.pick(specials), g.pick(specials)
        b.line(f"{fn}(cast({t}) {x}, cast({t}) {y});")
    conv = g.fresh("conv")
    b.decl(
        f"{conv} :: no_inline (v: {t}) {{\n"
        "    if v >= -100.0 && v <= 100.0 {\n"
        '        print("% % % %\\n", cast(s8) v, cast(s16) v, cast(s32) v, cast(s64) v);\n'
        "        if v >= 0 print(\"% % % %\\n\", cast(u8) v, cast(u16) v, cast(u32) v, cast(u64) v);\n"
        "    }\n"
        '    print("% % %\\n", floor(cast(float64) v), ceil(cast(float64) v), abs(v));\n'
        "}"
    )
    for _ in range(3):
        b.line(f"{conv}({g.pick(['-99.5', '99.5', '0.5', '-0.5', '1.5', '2.5', '-2.5', '100.0', '-100.0', '12.999'])});")
    big = g.fresh("big")
    b.decl(
        f"{big} :: no_inline (v: u64, w: s64) {{\n"
        "    a := cast(float64) v; c := cast(float32) v; d := cast(float64) w; e := cast(float32) w;\n"
        '    print("% % % %\\n", a, c, d, e);\n'
        '    if a >= 0 && a < 18000000000000000000.0 print("%\\n", cast(u64) a);\n'
        "}"
    )
    for _ in range(3):
        b.line(f"{big}({g.int_value('u64')}, {g.int_value('s64')});")


def context_changes(b):
    g = b.g
    depth = g.fresh("ctx_depth")
    b.decl(f"#add_context {depth}: int = {g.r.randint(0, 9)};")
    fn = g.fresh("ctx_show")
    b.decl(f'{fn} :: () {{ print("depth % indent %\\n", context.{depth}, context.print_style.default_format_int.base); }}')
    rec = g.fresh("ctx_rec")
    b.decl(
        f"{rec} :: (n: int) {{\n    if n == 0 {{ {fn}(); return; }}\n    new_context := context;\n"
        f"    new_context.{depth} += n;\n    push_context new_context {{ {rec}(n - 1); }}\n    {fn}();\n}}"
    )
    b.line(f"{fn}();")
    b.line(f"{rec}({g.r.randint(1, 6)});")
    b.line("{")
    b.line("    new_context := context;")
    b.line(f"    new_context.{depth} = {g.r.randint(10, 99)};")
    b.line(f"    new_context.print_style.default_format_int.base = {g.pick([2, 8, 10, 16])};")
    b.line(f"    push_context new_context {{ {fn}(); print(\"%\\n\", {g.r.randint(10, 100000)}); }}")
    b.line("}")
    b.line(f"{fn}();")
    pool = g.fresh("pool")
    b.line(f"{pool}: Pool;")
    b.line(f"set_allocators(*{pool});")
    b.line(f"{{ pc := context; pc.allocator = .{{pool_allocator_proc, *{pool}}};")
    b.line("  push_context pc {")
    b.line("      xs: [..] s64;")
    b.line(f"      for 0..{g.r.randint(1, 500)} array_add(*xs, it * {g.r.randint(1, 99)});")
    b.line("      total: s64; for xs total += it;")
    b.line('      print("% %\\n", xs.count, total);')
    b.line("  }")
    b.line("}")
    b.line(f"release(*{pool});")


def defers(b):
    g = b.g
    fn = g.fresh("deferred")
    lines = [f"{fn} :: (n: int, stop: int) -> int {{", "    total := 0;", '    defer print("exit total %\\n", total);']
    lines.append("    for i: 0..n {")
    lines.append('        defer print("iter % done\\n", i);')
    lines.append("        {")
    lines.append('            defer print("inner %\\n", i);')
    lines.append("            if i == stop return total + 100;")
    k = g.r.randint(0, 3)
    lines.append(f"            if i == {k} continue;")
    lines.append(f"            if i == {k + 3} break;")
    lines.append("            total += i;")
    lines.append("        }")
    lines.append(f"        if i % {g.r.randint(2, 4)} == 0 {{")
    lines.append('            defer print("cond %\\n", i);')
    lines.append("            total *= 2;")
    lines.append("        }")
    lines.append("    }")
    lines.append("    total += 1;")
    lines.append("    return total;")
    lines.append("}")
    b.decl("\n".join(lines))
    for _ in range(3):
        b.line(f'print("= %\\n", {fn}({g.r.randint(0, 9)}, {g.r.randint(-1, 9)}));')
    rv = g.fresh("ret_val")
    b.decl(
        f"{rv} :: () -> int, string {{\n    x := {g.r.randint(1, 99)};\n    defer x += 1;\n    return x, \"v\";\n}}"
    )
    b.line(f"a, s := {rv}();")
    b.line('print("% %\\n", a, s);')
    w = g.fresh("wd")
    b.line(f"{w} := 0;")
    b.line(f"while {w} < {g.r.randint(2, 7)} {{")
    b.line(f"    defer {w} += 1;")
    b.line(f'    defer print("w %\\n", {w});')
    b.line(f"    if {w} == {g.r.randint(0, 3)} continue;")
    b.line('    print("body\\n");')
    b.line("}")


def threads(b):
    g = b.g
    work = g.fresh("Work")
    b.decl(f"{work} :: struct {{\n    seed: u64;\n    steps: int;\n    result: u64;\n    data: [32] u8;\n}}")
    proc = g.fresh("worker")
    b.decl(
        f"{proc} :: (thread: *Thread) -> s64 {{\n"
        f"    w := cast(*{work}) thread.data;\n"
        "    h := w.seed;\n"
        "    for 0..w.steps - 1 {\n"
        "        h = h * 0x100000001b3 ^ cast(u64) it;\n"
        "        w.data[it % 32] += cast,trunc(u8) h;\n"
        "    }\n"
        "    w.result = h;\n"
        "    return cast,no_check(s64) (h % 97);\n}"
    )
    n = g.r.randint(1, 8)
    b.line(f"works: [{n}] {work};")
    b.line(f"ts: [{n}] Thread;")
    b.line(f"for i: 0..{n - 1} {{")
    b.line(f"    works[i].seed = cast(u64) i * {g.int_value('u64')} + {g.r.randint(1, 99999)};")
    b.line(f"    works[i].steps = {g.r.randint(1, 20000)};")
    b.line(f"    assert(thread_init(*ts[i], {proc}));")
    b.line("    ts[i].data = *works[i];")
    b.line("    thread_start(*ts[i]);")
    b.line("}")
    b.line(f"for i: 0..{n - 1} {{")
    b.line("    thread_is_done(*ts[i], -1);")
    b.line('    total := 0; for works[i].data total += it;')
    b.line('    print("% % %\\n", i, works[i].result, total);')
    b.line("    thread_deinit(*ts[i]);")
    b.line("}")


def big_frames(b):
    g = b.g
    fn = g.fresh("big_frame")
    n = g.pick([100, 1000, 8000, 60000, 300000])
    t = g.pick(INT_TYPES)
    s = make_struct(b)
    show = printer(b, s)
    lines = [f"{fn} :: no_inline (seed: u64, depth: int) -> u64 {{"]
    lines.append(f"    a: [{n}] {t};")
    lines.append(f"    b: [{g.pick([1, 17, 4096])}] u8;")
    lines.append(f"    for 0..a.count - 1 a[it] = cast,trunc({t}) (seed + cast(u64) it * {g.r.randint(1, 99)});")
    lines.append("    for 0..b.count - 1 b[it] = cast,trunc(u8) (seed >> (it % 8));")
    k = g.r.randint(1, 60)
    for i in range(k):
        lines.append(f"    v{i}: u64 = seed * {g.r.randint(1, 1000000)} + {i};")
    fv = g.r.randint(0, 24)
    for i in range(fv):
        lines.append(f"    d{i}: float64 = cast(float64) (seed % {g.r.randint(2, 100)}) + {i}.5;")
    lines.append(f"    sv: {s.name};")
    for line in fill(b, "sv", s):
        lines.append("    " + line)
    lines.append("    other: u64;")
    lines.append(f"    if depth > 0 other = {fn}(seed + 1, depth - 1);")
    lines.append("    h: u64 = other;")
    lines.append("    for a h = h * 31 + cast,no_check(u64) it;")
    lines.append("    for b h = h * 37 + it;")
    for i in range(k):
        lines.append(f"    h = h * 41 ^ v{i};")
    if fv:
        lines.append("    ds: float64 = " + " + ".join(f"d{i}" for i in range(fv)) + ";")
        lines.append('    print("ds %\\n", ds);')
    lines.append(f'    if depth == 0 {show}("deep", sv);')
    lines.append("    return h;")
    lines.append("}")
    b.decl("\n".join(lines))
    b.line(f'print("%\\n", {fn}({g.int_value("u64")}, {g.r.randint(0, 2 if n > 100000 else 6)}));')


def wide_switch(b):
    g = b.g
    t = g.pick(INT_TYPES)
    bits, signed = BITS[t], t[0] == "s"
    lo, hi = (-(1 << (bits - 1)), (1 << (bits - 1)) - 1) if signed else (0, (1 << bits) - 1)
    style = g.pick(["dense", "sparse", "clustered", "full"])
    if style == "dense":
        start = g.r.randint(lo, max(lo, hi - 200))
        keys = [start + i for i in range(g.r.randint(5, 200))]
    elif style == "sparse":
        keys = list({g.r.randint(lo, hi) for _ in range(g.r.randint(3, 60))} | {lo, hi})
    elif style == "full" and bits == 8:
        keys = list(range(lo, hi + 1))
    else:
        keys = []
        for _ in range(g.r.randint(2, 6)):
            s = g.r.randint(lo, hi - 40)
            keys += [s + i for i in range(g.r.randint(1, 30))]
    keys = sorted({k for k in keys if lo <= k <= hi})
    g.r.shuffle(keys)
    fn = g.fresh("sw")
    out = [f"{fn} :: no_inline (x: {t}) -> int {{", "    r := 0;", "    if x == {"]
    default_at = g.r.randint(0, len(keys))
    for i, k in enumerate(keys):
        lit = f"{k}" if k != -(1 << 63) else "-9223372036854775807 - 1"
        if k == -(1 << 63):
            lit = "S64_MIN"
        through = " #through;" if g.chance(0.05) and i + 1 < len(keys) and i + 1 != default_at else ""
        if i == default_at:
            out.append("        case; r += 1000000;")
        out.append(f"        case {lit}; r += {i + 1};{through}")
    out.append("    }")
    out.append("    return r;")
    out.append("}")
    b.decl("\n".join(out))
    probe = keys[: min(len(keys), 12)] + [lo, hi, 0, 1]
    probe += [min(hi, k + 1) for k in keys[:6]] + [max(lo, k - 1) for k in keys[:6]]
    for p in probe:
        lit = "S64_MIN" if p == -(1 << 63) else str(p)
        b.line(f'print("% ", {fn}(cast({t}) {lit}));' if p != -(1 << 63) else f'print("% ", {fn}(S64_MIN));')
    b.line('print("\\n");')
    ss = g.fresh("ssw")
    words = g.r.sample(["a", "b", "ab", "abc", "abd", "", "hello", "world", "x" * 40, "x" * 39 + "y"], 6)
    b.decl(
        f"{ss} :: (s: string) -> int {{\n    if s == {{\n"
        + "".join(f'        case "{w}"; return {i};\n' for i, w in enumerate(words))
        + "    }\n    return -1;\n}"
    )
    for w in words + ["zz", "abcd"]:
        b.line(f'print("% ", {ss}("{w}"));')
    b.line('print("\\n");')


def returns(b):
    g = b.g
    types = [g.pick(SCALARS + ["string"]) for _ in range(g.r.randint(2, 6))]
    s = make_struct(b)
    show = printer(b, s)
    fn = g.fresh("multi")
    lines = [f"{fn} :: no_inline (k: int) -> {', '.join(types)}, {s.name} {{", f"    v: {s.name};"]
    for line in fill(b, "v", s):
        lines.append("    " + line)
    lines.append(f"    return {', '.join(g.value(t) for t in types)}, v;")
    lines.append("}")
    b.decl("\n".join(lines))
    names = [g.fresh("m") for _ in types]
    sv = g.fresh("msv")
    b.line(f"{', '.join(names)}, {sv} := {fn}(1);")
    b.line(f'print("{" ".join("%" for _ in names)}\\n", {", ".join(names)});')
    b.line(f'{show}("multi", {sv});')
    d = g.fresh("defaults")
    b.decl(f"{d} :: (a: int, b: int = {g.r.randint(0, 9)}, c := \"c\", d: float64 = 1.5) -> int, int {{\n    print(\"% % % %\\n\", a, b, c, d);\n    return a + b, a - b;\n}}")
    b.line(f"{d}(1);")
    b.line(f'{d}(2, d = {g.float_value("float64")});')
    b.line(f"{d}(c = \"z\", a = {g.r.randint(0, 100)});")
    b.line(f"r1, r2 := {d}(3, 4);")
    b.line('print("% %\\n", r1, r2);')


def arrays(b):
    g = b.g
    s = make_struct(b)
    show = printer(b, s)
    n = g.r.randint(2, 6)
    a = g.fresh("arr")
    b.line(f"{a}: [{n}] {s.name};")
    for i in range(n):
        for line in fill(b, f"{a}[{i}]", s):
            b.line(line)
    c = g.fresh("copy")
    b.line(f"{c} := {a};")
    i, j = g.r.randint(0, n - 1), g.r.randint(0, n - 1)
    b.line(f"{a}[{i}] = {a}[{j}];")
    b.line(f'for {c} {show}("copy", it);')
    b.line(f"{a}_dyn: [..] {s.name};")
    b.line(f"for {a} array_add(*{a}_dyn, it);")
    b.line(f"for * {a}_dyn {{ x := it.*; it.* = {c}[it_index]; {c}[it_index] = x; }}")
    b.line(f"array_ordered_remove_by_index(*{a}_dyn, {g.r.randint(0, n - 1)});")
    b.line(f'for {a}_dyn {show}("dyn", it);')
    b.line(f"{a}_view: [] {s.name} = {c};")
    b.line(f'for < {a}_view {show}("rev", it);')
    two = g.fresh("grid")
    t = g.pick(INT_TYPES)
    w, h = g.r.randint(1, 5), g.r.randint(1, 5)
    b.line(f"{two}: [{h}] [{w}] {t};")
    b.line(f"for y: 0..{h - 1} for x: 0..{w - 1} {two}[y][x] = cast,trunc({t}) (y * {g.r.randint(1, 99)} + x);")
    b.line(f"g2 := {two};")
    b.line(f"{two}[0][0] += 1;")
    b.line(f'print("% %\\n", {two}, g2);')


def global_data(b):
    """Initialized globals and compile-time values placed in the program: strings, arrays, views, procedures."""
    g = b.g
    s = make_struct(b)
    show = printer(b, s)
    name = g.fresh("Entry")
    b.decl(
        f"{name} :: struct {{\n    label: string;\n    value: {s.name};\n    op: (s64) -> s64;\n"
        "    tags: [] string;\n    next: int;\n}"
    )
    ops = []
    for _ in range(3):
        op = g.fresh("gop")
        b.decl(f"{op} :: (x: s64) -> s64 {{ return x {g.pick(['+', '*', '^'])} {g.r.randint(2, 99)}; }}")
        ops.append(op)
    make = g.fresh("make_entries")
    n = g.r.randint(1, 5)
    lines = [f"{make} :: () -> [{n}] {name} {{", f"    r: [{n}] {name};", f"    for i: 0..{n - 1} {{"]
    lines.append('        r[i].label = tprint("entry %", i);')
    for p, st in leaves(s, "r[i].value"):
        v = g.value(st)
        lines.append(f"        {p} = {v};")
    lines.append(f"        if i == {{ case 0; r[i].op = {ops[0]}; case 1; r[i].op = {ops[1]}; case; r[i].op = {ops[2]}; }}")
    lines.append(f"        r[i].next = (i + 1) % {n};")
    lines.append("    }")
    lines.append('    r[0].tags = .["x", "yy"];')
    lines.append("    return r;")
    lines.append("}")
    b.decl("\n".join(lines))
    const = g.fresh("ENTRIES")
    b.decl(f"{const} :: #run {make}();")
    glob = g.fresh("g_entries")
    b.decl(f"{glob} := #run {make}();")
    dump = g.fresh("dump_entry")
    b.decl(
        f"{dump} :: (e: {name}) {{\n    print(\"% % % %\\n\", e.label, e.op(17), e.tags, e.next);\n"
        f'    {show}("v", e.value);\n}}'
    )
    b.line(f"for {const} {dump}(it);")
    b.line(f"rt := {make}();")
    b.line(f"for rt {dump}(it);")
    b.line(f"i := 0; for 0..{n} {{ {dump}({glob}[i]); {glob}[i].next += 10; {glob}[i].op = {ops[2]}; i = (i + 1) % {n}; }}")
    b.line(f"for {glob} {dump}(it);")
    t = g.pick(INT_TYPES)
    big = g.fresh("table")
    k = g.r.randint(1, 3000)
    b.decl(f"{big}: [{k}] {t};")
    zeros = g.fresh("zeros")
    b.decl(f"{zeros}: [{g.r.randint(1, 100000)}] u8;")
    lit = g.fresh("LIT")
    b.decl(f"{lit} := {t}.[{', '.join(g.int_value(t) for _ in range(g.r.randint(1, 20)))}];")
    b.line(f"for 0..{k - 1} {big}[it] = cast,trunc({t}) it;")
    b.line(f'z := 0; for {zeros} z += it; {zeros}[{zeros}.count - 1] = 3; print("% % % %\\n", z, {big}[{k - 1}], {lit}, {zeros}[{zeros}.count - 1]);')


def heap(b):
    g = b.g
    s = make_struct(b)
    node = g.fresh("Node")
    b.decl(f"{node} :: struct {{\n    value: {s.name};\n    key: int;\n    next: *{node};\n}}")
    show = printer(b, s)
    b.line(f"head: *{node};")
    n = g.r.randint(1, 30)
    b.line(f"for i: 0..{n - 1} {{")
    b.line(f"    node := New({node});")
    b.line(f"    node.key = (i * {g.r.randint(1, 1000)} + {g.r.randint(0, 100)}) % {g.r.randint(2, 500)};")
    for p, st in leaves(s, "node.value"):
        b.line(f"    {p} = {g.value(st)};")
    b.line("    node.next = head;")
    b.line("    head = node;")
    b.line("}")
    b.line("keys: [..] int;")
    b.line("for_node := head;")
    b.line("while for_node { array_add(*keys, for_node.key); for_node = for_node.next; }")
    b.line("quick_sort(keys, (a, b) => a - b);")
    b.line('print("%\\n", keys);')
    b.line("sb: String_Builder;")
    b.line('for keys append(*sb, tprint("%,", it));')
    b.line("print_to_builder(*sb, \"[% %]\", keys.count, head.key);")
    b.line('text := builder_to_string(*sb);')
    b.line('print("%\\n", text);')
    b.line(f'{show}("head", head.value);')
    b.line("table: Table(string, int);")
    b.line(f"for i: 0..{g.r.randint(1, 60)} table_set(*table, tprint(\"k%\", i % {g.r.randint(1, 40)}), i);")
    b.line(f"for i: 0..{g.r.randint(1, 10)} {{ v, ok := table_find(*table, tprint(\"k%\", i)); print(\"% % \", v, ok); }}")
    b.line('print("\\n");')
    b.line("while head { nx := head.next; free(head); head = nx; }")


def overloads(b):
    """Operators, overloads and polymorphs over vector-like structs."""
    g = b.g
    t = g.pick(INT_TYPES + FLOAT_TYPES)
    n = g.r.randint(2, 6)
    v = g.fresh("Vec")
    b.decl(f"{v} :: struct {{\n" + "".join(f"    c{i}: {t};\n" for i in range(n)) + "}")
    for op in ["+", "-", "*"]:
        b.decl(
            f"operator {op} :: (a: {v}, b: {v}) -> {v} {{\n    r: {v};\n"
            + "".join(f"    r.c{i} = a.c{i} {op} b.c{i};\n" for i in range(n))
            + "    return r;\n}"
        )
    b.decl(f"operator == :: (a: {v}, b: {v}) -> bool {{ return " + " && ".join(f"a.c{i} == b.c{i}" for i in range(n)) + "; }")
    b.decl(f"operator *= :: (a: *{v}, k: {t}) {{ " + " ".join(f"a.c{i} *= k;" for i in range(n)) + " }")
    b.decl(f"operator [] :: (a: {v}, i: int) -> {t} {{ if i == {{ " + " ".join(f"case {i}; return a.c{i};" for i in range(n)) + " } return 0; }")
    show = g.fresh("vshow")
    b.decl(f'{show} :: (a: {v}) {{ for i: 0..{n - 1} print("% ", a[i]); print("\\n"); }}')
    names = []
    for _ in range(3):
        x = g.fresh("vx")
        b.line(f"{x}: {v};")
        for i in range(n):
            b.line(f"{x}.c{i} = {g.value(t)};")
        names.append(x)
    a, c, d = names
    b.line(f"{show}({a} + {c} * {d});")
    b.line(f"{show}(({a} - {c}) * ({d} + {a}));")
    b.line(f"{a} += {c}; {show}({a});")
    b.line(f"{a} -= {d}; {show}({a});")
    b.line(f"{a} *= {g.value(t)}; {show}({a});")
    b.line(f'print("% % %\\n", {a} == {c}, {c} == {c}, {a} != {d});')
    poly = g.fresh("fold")
    b.decl(f"{poly} :: (xs: [] $T) -> T {{ r := xs[0]; for 1..xs.count - 1 r = r + xs[it]; return r; }}")
    b.line(f"{show}({poly}({v}.[{a}, {c}, {d}]));")
    om = g.fresh("over")
    for tt in ["s32", "s64", "float64", "u8", "string"]:
        b.decl(f'{om} :: (x: {tt}) {{ print("{tt} %\\n", x); }}')
    b.line(f'{om}({g.r.randint(0, 100)}); {om}(cast(u8) 3); {om}(cast(s32) -4); {om}(1.25); {om}("s");')


def traps(b):
    """A failing run-time check: every backend must stop at the same point, after the same output."""
    g = b.g
    kind = g.pick(["index", "cast", "slice", "none", "none"])
    n = g.r.randint(1, 8)
    fn = g.fresh("touch")
    b.decl(f"{fn} :: no_inline (a: [] s64, i: int) -> s64 {{ return a[i]; }}")
    cv = g.fresh("narrowing")
    small = g.pick(["s8", "u8", "s16", "u16"])
    b.decl(f"{cv} :: no_inline (x: s64) -> {small} {{ return cast({small}) x; }}")
    b.line(f"arr: [{n}] s64;")
    b.line(f"for 0..{n - 1} arr[it] = it * 3;")
    b.line('print("before\\n");')
    if kind == "index":
        b.line(f'print("%\\n", {fn}(arr, {g.pick([n, -1, n + 100])}));')
    elif kind == "cast":
        b.line(f'print("%\\n", {cv}({g.pick([40000 * 3, -70000])}));')
    else:
        b.line(f'print("% %\\n", {fn}(arr, {n - 1}), {cv}({g.r.randint(0, 100)}));')
    b.line('print("after\\n");')


BLOCKS = [
    by_value, unions, proc_pointers, polymorphs, macros, for_expansion, using_blocks, enums, anys, varargs,
    narrow_ints, floats, context_changes, defers, threads, big_frames, wide_switch, returns, arrays,
    global_data, heap, overloads, traps,
]


def generate(seed, only=None):
    g = Gen(seed)
    chosen = [f for f in BLOCKS if f.__name__ in only] if only else g.r.sample(BLOCKS, g.r.randint(3, 6))
    # A trap ends the program, so it goes last.
    chosen.sort(key=lambda f: f is traps)
    blocks = []
    for f in chosen:
        # A block's choices depend only on the seed and its name, so keeping one block keeps its program.
        g.r = random.Random(f"{seed}:{f.__name__}")
        g.n = 100 * (BLOCKS.index(f) + 1)
        b = Block(g, f.__name__)
        f(b)
        blocks.append(b)
    out = [f"// Generated by tools/differential/jaigen_features.py, seed {seed}.", '#import "Basic";', '#import "Math";',
           '#import "Pool";', '#import "String";', '#import "Sort";',
           '#import "Hash_Table";']
    if any(b.name == "threads" for b in blocks):
        out.append('#import "Thread";')
    out.append("")
    for b in blocks:
        out.extend(b.decls)
        out.append("")
        out.append(f"run_{b.name} :: () {{")
        out.extend("    " + x for x in b.body)
        out.append("}")
        out.append("")
    out.append("main :: () {")
    for b in blocks:
        out.append(f'    print("== {b.name}\\n");')
        out.append(f"    run_{b.name}();")
    out.append("}")
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("seed", type=int, nargs="?")
    ap.add_argument("--only", help="comma-separated block names")
    ap.add_argument("--list", action="store_true", help="print the block names")
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.list:
        print("\n".join(f.__name__ for f in BLOCKS))
        return
    if a.seed is None:
        ap.error("SEED is required")
    only = a.only.split(",") if a.only else None
    unknown = set(only or []) - {f.__name__ for f in BLOCKS}
    if unknown:
        ap.error(f"no block named {', '.join(sorted(unknown))} (--list prints the names)")
    text = generate(a.seed, only)
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            f.write(text)
    else:
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
