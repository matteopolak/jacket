#!/usr/bin/env python3
"""Generate stdlib/Extensions/Ease/tests/generated.jai: reference values for curves, bezier, steps, damp and springs.

    PYTHONPATH=tools python3 tools/generators/gen_ease_cases.py [--formatter <jaifmt>] [--check]

The values come from a second implementation that shares no code with the module, in 64-bit floats and
exact fractions: the curves written as in the published easing-function collections (Penner's equations
as listed on easings.net), the CSS Easing Level 1 cubic-bezier (bisection on x, tangent extension
outside 0..1) and steps() algorithms, the closed form of exponential decay, and the closed form of a
critically damped spring. The inputs are fixed grids and a fixed seed, so the file only changes when
this script does. Edit the tables below, then run the script without --check to rewrite the file.
"""

from decimal import Decimal
from fractions import Fraction
import math
import random

from generators.jai_codegen import emit_generated, generator_parser
from toolkit.repo import ROOT

OUTPUTS = [
    "stdlib/Extensions/Ease/tests/generated.jai",
]
FORMATTED = True

SEED = 20240612
GRID = [k / 20 for k in range(21)]

C1 = 1.70158
C2 = C1 * 1.525
C3 = C1 + 1
C4 = 2 * math.pi / 3
C5 = 2 * math.pi / 4.5


def out_bounce(x):
    n1, d1 = 7.5625, 2.75
    if x < 1 / d1:
        return n1 * x * x
    if x < 2 / d1:
        x -= 1.5 / d1
        return n1 * x * x + 0.75
    if x < 2.5 / d1:
        x -= 2.25 / d1
        return n1 * x * x + 0.9375
    x -= 2.625 / d1
    return n1 * x * x + 0.984375


def power_family(p):
    def easy_in(x):
        return x**p

    def easy_out(x):
        return 1 - (1 - x) ** p

    def easy_in_out(x):
        return 2 ** (p - 1) * x**p if x < 0.5 else 1 - (-2 * x + 2) ** p / 2

    return easy_in, easy_out, easy_in_out


def expo_in(x):
    return 0 if x == 0 else 2 ** (10 * x - 10)


def expo_out(x):
    return 1 if x == 1 else 1 - 2 ** (-10 * x)


def expo_in_out(x):
    if x == 0:
        return 0
    if x == 1:
        return 1
    return 2 ** (20 * x - 10) / 2 if x < 0.5 else (2 - 2 ** (-20 * x + 10)) / 2


def elastic_in(x):
    if x in (0, 1):
        return x
    return -(2 ** (10 * x - 10)) * math.sin((x * 10 - 10.75) * C4)


def elastic_out(x):
    if x in (0, 1):
        return x
    return 2 ** (-10 * x) * math.sin((x * 10 - 0.75) * C4) + 1


def elastic_in_out(x):
    if x in (0, 1):
        return x
    if x < 0.5:
        return -(2 ** (20 * x - 10) * math.sin((20 * x - 11.125) * C5)) / 2
    return 2 ** (-20 * x + 10) * math.sin((20 * x - 11.125) * C5) / 2 + 1


CURVES = {
    "linear": lambda x: x,
    "in_sine": lambda x: 1 - math.cos(x * math.pi / 2),
    "out_sine": lambda x: math.sin(x * math.pi / 2),
    "in_out_sine": lambda x: -(math.cos(math.pi * x) - 1) / 2,
    "in_expo": expo_in,
    "out_expo": expo_out,
    "in_out_expo": expo_in_out,
    "in_circ": lambda x: 1 - math.sqrt(1 - x * x),
    "out_circ": lambda x: math.sqrt(1 - (x - 1) ** 2),
    "in_out_circ": lambda x: (1 - math.sqrt(1 - (2 * x) ** 2)) / 2 if x < 0.5 else (math.sqrt(1 - (-2 * x + 2) ** 2) + 1) / 2,
    "in_back": lambda x: C3 * x**3 - C1 * x * x,
    "out_back": lambda x: 1 + C3 * (x - 1) ** 3 + C1 * (x - 1) ** 2,
    "in_out_back": lambda x: ((2 * x) ** 2 * ((C2 + 1) * 2 * x - C2)) / 2 if x < 0.5 else ((2 * x - 2) ** 2 * ((C2 + 1) * (x * 2 - 2) + C2) + 2) / 2,
    "in_elastic": elastic_in,
    "out_elastic": elastic_out,
    "in_out_elastic": elastic_in_out,
    "in_bounce": lambda x: 1 - out_bounce(1 - x),
    "out_bounce": out_bounce,
    "in_out_bounce": lambda x: (1 - out_bounce(1 - 2 * x)) / 2 if x < 0.5 else (1 + out_bounce(2 * x - 1)) / 2,
    "smoothstep": lambda x: x * x * (3 - 2 * x),
    "smootherstep": lambda x: x * x * x * (x * (x * 6 - 15) + 10),
}

for name, power in (("quad", 2), ("cubic", 3), ("quart", 4), ("quint", 5)):
    CURVES["in_" + name], CURVES["out_" + name], CURVES["in_out_" + name] = power_family(power)

# The CSS keywords, as cubic-bezier control points, and curves that leave 0..1.
BEZIERS = [
    (0.25, 0.1, 0.25, 1.0),
    (0.42, 0.0, 1.0, 1.0),
    (0.0, 0.0, 0.58, 1.0),
    (0.42, 0.0, 0.58, 1.0),
    (0.5, 1.0, 0.5, 0.0),
    (0.0, 1.5, 1.0, 1.5),
    (0.0, -0.5, 1.0, -0.5),
    (0.68, -0.55, 0.265, 1.55),
    (0.1, 0.9, 0.9, 0.1),
    (1.0, 0.0, 0.0, 1.0),
    (0.0, 0.0, 1.0, 1.0),
]
BEZIER_INPUTS = [-0.25, -0.01, 0.0, 0.05, 0.1, 0.25, 0.4, 0.5, 0.6, 0.75, 0.9, 0.95, 1.0, 1.01, 1.25]


def bezier(x1, y1, x2, y2, x):
    """CSS Easing Level 1 cubic-bezier: solve x(s) by bisection, extend with the end tangents outside 0..1."""
    if x in (0, 1):
        return float(x)
    if x < 0:
        slope = y1 / x1 if x1 > 0 else (y2 / x2 if y1 == 0 and x2 > 0 else 0)
        return slope * x
    if x > 1:
        slope = (y2 - 1) / (x2 - 1) if x2 < 1 else ((y1 - 1) / (x1 - 1) if y2 == 1 and x1 < 1 else 0)
        return 1 + slope * (x - 1)

    def point(p1, p2, s):
        u = 1 - s
        return 3 * u * u * s * p1 + 3 * u * s * s * p2 + s**3

    low, high = 0.0, 1.0
    for _ in range(80):
        middle = (low + high) / 2
        if point(x1, x2, middle) < x:
            low = middle
        else:
            high = middle
    return point(y1, y2, (low + high) / 2)


JUMPS = ["end", "start", "none", "both"]
STEP_COUNTS = [1, 2, 3, 4, 5, 8]
STEP_INPUTS = [Fraction(k, 64) for k in range(-16, 81)]


def steps(n, jump, t):
    """CSS Easing Level 1 step easing function, in exact fractions."""
    jumps = {"end": n, "start": n, "none": n - 1, "both": n + 1}[jump]
    if jumps < 1:
        return t
    current = math.floor(t * n)
    if jump in ("start", "both"):
        current += 1
    if t >= 0 and current < 0:
        current = 0
    if t <= 1 and current > jumps:
        current = jumps
    return Fraction(current, jumps)


def decimal(value):
    """`value` with 8 significant digits, plenty for the tolerances of the tests."""
    return format(Decimal(f"{value:.8g}"), "f")


def short(value, places):
    """`value` rounded to `places` decimals: a literal a 32-bit float holds, used for inputs."""
    return format(Decimal(f"{round(value, places):.{places}f}"), "f")


def literal_rows(rows):
    return "\n".join("    .{ " + ", ".join(r) + " }," for r in rows)


def curve_rows():
    return [[f'"{name}"', name, ".[" + ", ".join(decimal(f(x)) for x in GRID) + "]"] for name, f in CURVES.items()]


def bezier_rows():
    return [[decimal(v) for v in (*control, x, bezier(*control, x))] for control in BEZIERS for x in BEZIER_INPUTS]


def step_rows():
    rows = []
    for n in STEP_COUNTS:
        for jump in JUMPS:
            if jump == "none" and n < 2:
                continue
            for t in STEP_INPUTS:
                rows.append([str(n), f".{jump.upper()}", decimal(float(t)), decimal(float(steps(n, jump, t)))])
    return rows


def damp_rows(rng):
    rows = []
    for _ in range(40):
        start, target = round(rng.uniform(-50, 50), 3), round(rng.uniform(-50, 50), 3)
        rate, dt = round(rng.uniform(0.5, 20), 3), round(rng.uniform(0.001, 0.5), 4)
        want = target + (start - target) * math.exp(-rate * dt)
        rows.append([short(start, 3), short(target, 3), short(rate, 3), short(dt, 4), decimal(want)])
    return rows


def spring_rows(rng):
    """Critically damped spring: x(t) = (x0 + (v0 + w x0) t) e^(-w t), v(t) = (v0 - w (v0 + w x0) t) e^(-w t), x0 the offset from the target."""
    rows = []
    for _ in range(40):
        omega = round(rng.uniform(1, 30), 3)
        start, velocity, target = round(rng.uniform(-20, 20), 3), round(rng.uniform(-30, 30), 3), round(rng.uniform(-20, 20), 3)
        t = round(rng.uniform(0.001, 0.6), 4)
        offset = start - target
        carry = velocity + omega * offset
        decay = math.exp(-omega * t)
        position = target + (offset + carry * t) * decay
        speed = (velocity - omega * carry * t) * decay
        rows.append([short(omega, 3), short(start, 3), short(velocity, 3), short(target, 3), short(t, 4), decimal(position), decimal(speed)])
    return rows


HEADER = """// Generated by tools/generators/gen_ease_cases.py: do not edit; see its docstring to change or rerun it.
// Reference values for every curve, cubic-bezier, steps, damp and the spring, from an independent
// implementation (Penner's equations as published, CSS Easing Level 1 algorithms, closed forms).
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Ease";

Curve_Case :: struct {
    name: string;
    curve: Easing;
    values: [21] float64; // at t = 0, 0.05, ... 1
}

Bezier_Case :: struct {
    x1: float32;
    y1: float32;
    x2: float32;
    y2: float32;
    t: float32;
    want: float64;
}

Steps_Case :: struct {
    n: int;
    jump: Step_Jump;
    t: float32;
    want: float64;
}

Damp_Case :: struct {
    start: float32;
    target: float32;
    rate: float32;
    dt: float32;
    want: float64;
}

Spring_Case :: struct {
    frequency: float32;
    start: float32;
    velocity: float32;
    target: float32;
    dt: float32;
    value: float64;
    speed: float64;
}

generated_within :: (got: float64, want: float64, tolerance: float64, label: string, loc := #caller_location) {
    if abs(got - want) <= tolerance return;
    expect(false, tprint("%: got %, want % (tolerance %)", label, got, want, tolerance), loc);
}

"""

TESTS = """
curves_match_reference_values :: () {
    for GENERATED_CURVES {
        for k: 0..20 {
            t := cast(float32) k / 20;
            generated_within(it.curve(t), it.values[k], 0.00002, tprint("% at %", it.name, t));
        }
    }
} @test

cubic_bezier_matches_reference_values :: () {
    for GENERATED_BEZIERS {
        label := tprint("cubic-bezier(%, %, %, %) at %", it.x1, it.y1, it.x2, it.y2, it.t);
        generated_within(cubic_bezier(it.x1, it.y1, it.x2, it.y2, it.t), it.want, 0.00002, label);
    }
} @test

steps_match_reference_values :: () {
    for GENERATED_STEPS {
        label := tprint("steps(%, %) at %", it.n, it.jump, it.t);
        generated_within(steps(it.n, it.t, it.jump), it.want, 0.0000005, label);
    }
} @test

damp_matches_the_closed_form :: () {
    for GENERATED_DAMPS {
        label := tprint("damp from % to % rate % dt %", it.start, it.target, it.rate, it.dt);
        generated_within(damp(it.start, it.target, it.rate, it.dt), it.want, 0.0001, label);
    }
} @test

spring_matches_the_closed_form :: () {
    for GENERATED_SPRINGS {
        label := tprint("spring w % from % v % to % after %", it.frequency, it.start, it.velocity, it.target, it.dt);

        // One step of the whole interval, and ten steps of a tenth of it, give the exact solution.
        whole := make_spring(it.start, it.frequency);
        whole.velocity = it.velocity;
        value := update(*whole, it.target, it.dt);
        generated_within(value, it.value, 0.0002, label);
        generated_within(whole.velocity, it.speed, 0.002, label);

        split := make_spring(it.start, it.frequency);
        split.velocity = it.velocity;
        for step: 1..10 value = update(*split, it.target, it.dt / 10);
        generated_within(value, it.value, 0.0005, label);
        generated_within(split.velocity, it.speed, 0.005, label);
    }
} @test
"""


def main():
    args = generator_parser(__doc__).parse_args()
    rng = random.Random(SEED)
    source = HEADER
    source += "GENERATED_CURVES :: Curve_Case.[\n" + literal_rows(curve_rows()) + "\n];\n\n"
    source += "GENERATED_BEZIERS :: Bezier_Case.[\n" + literal_rows(bezier_rows()) + "\n];\n\n"
    source += "GENERATED_STEPS :: Steps_Case.[\n" + literal_rows(step_rows()) + "\n];\n\n"
    source += "GENERATED_DAMPS :: Damp_Case.[\n" + literal_rows(damp_rows(rng)) + "\n];\n\n"
    source += "GENERATED_SPRINGS :: Spring_Case.[\n" + literal_rows(spring_rows(rng)) + "\n];\n"
    source += TESTS
    emit_generated(ROOT / OUTPUTS[0], source, args.formatter, args.check)


if __name__ == "__main__":
    main()
