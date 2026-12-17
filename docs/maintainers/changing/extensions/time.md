# Changing Time

Notes for changing the code behind [Time](../../../extensions/time.md).

`module.jai` only loads the module's files. Public contracts and examples sit beside their code. Each file starts with its public procedures and keeps private helpers after `#scope_module`.

| File | Holds |
| --- | --- |
| `types.jai` | value, error and option types |
| `numeric.jai` | checked integer and 128-bit arithmetic |
| `civil.jai` | dates, clock readings, civil arithmetic |
| `instants.jai` | timestamps, durations, offsets |
| `spans.jai` | `until`/`since`, rounding, balancing, totals |
| `zone_load.jai` | TZif and POSIX loading, the zone cache, the handle registry |
| `zoned_date_time.jai` | offset lookup, civil-to-instant resolution, transitions |
| `ordering.jai` | `compare`, `equal`, `hash` |
| `text.jai` | ISO `parse` and `format` |
| `pattern.jai` | pattern `format` and `parse_format` |
| `interop.jai` | `Basic` time values and Json |

- Calendar differences start from an estimate taken from the calendar fields, then widen and bisect from it. A difference costs a few additions rather than a search over each unit.
- Civil-to-instant resolution only considers offsets in effect within 26 hours of the reading.
- Before implementing a phase, write its regression tests under this module.
- Add bounded TZif conformance data through the portable data-fixture workflow, not host zone files.
- Validate native and interpreter behavior, allocation balance and malformed-input offsets.
