# The Compiler module interface

Procedures and types of the `Compiler` module available to a metaprogram.

## Availability

The compiler can be used as a library at compile time, but it cannot be invoked at runtime. [@valigo-2025-02-27-opengl-loader-library-jai-from-scratch, 2:30:48]

Compiler routines are not callable outside the compiler, so invoking `Compiler.report` at runtime panics. [@jblow-stream-2021-03-22-metaprogram-stuff, 1:28:45]

## Reporting

`Compiler.report` replaces the deprecated compiler reporting APIs. [@kevin-finn-2021-08-02-building-rspec-style-testing-dsl-jai, 1:08:46]

The report categories separate items meant for users from items that concern the compiler. [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 2:00:46]

The compiler report does not yet accept a line and character range. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 4:00:58]

## Compiler code

`compiler_get_code()` takes an optional second argument, which supplies the scope that is copied into the returned `Code`. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14]
