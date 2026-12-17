// Result accounting only. Capability selection belongs to the canonical catalogue.
import type { CatalogueCase, PlayResult } from './play_types.ts';

export interface ContractResult {
  pass: boolean;
  why: string;
  output?: string;
}

export function playgroundContract(
  test: Partial<CatalogueCase>,
  result: PlayResult,
): ContractResult {
  const errors = (result.diagnostics ?? []).filter((d) => d.severity === 'error');
  const output =
    (result.stdout || '') +
    (result.stderr || '') +
    (result.rendered || '') +
    '\n' +
    errors.map((d) => d.message).join('\n');
  // Null is not a process exit. A diagnosed phase identifies compiler/runtime failure.
  const diagnosedFailure =
    result.exitCode === null &&
    errors.length > 0 &&
    ['compile', 'runtime'].includes(result.failurePhase ?? '');
  // The rendered diagnostic is what the command line prints: its `error[code]` header and
  // notes count, as they do for a native run.
  const hasDiagnostic = (text: string) =>
    errors.some((d) => d.message.includes(text)) || (result.rendered ?? '').includes(text);
  if (test.mode === 'check-fail') {
    if (!test.diagnostic_contains?.trim())
      return { pass: false, output, why: 'missing precise diagnostic' };
    const pass =
      diagnosedFailure &&
      result.failurePhase === 'compile' &&
      hasDiagnostic(test.diagnostic_contains);
    return { pass, output, why: pass ? '' : 'required precise rejection did not occur' };
  }
  const pass =
    'error_contains' in test
      ? diagnosedFailure
        ? // A trap ends the run with no exit status; a program that said why before it
          // trapped (a compiler primitive called at run time) wrote that to stderr.
          test.exit_code === 1 &&
          (hasDiagnostic(test.error_contains ?? '') ||
            (result.stderr ?? '').includes(test.error_contains ?? ''))
        : result.exitCode === test.exit_code && output.includes(test.error_contains ?? '')
      : result.exitCode === (test.exit_code ?? 0) &&
        errors.length === 0 &&
        (!('stdout' in test) || result.stdout === test.stdout) &&
        (!('stderr' in test) || (result.stderr || '') === test.stderr);
  return {
    pass,
    output,
    why: pass
      ? ''
      : 'exit ' +
        result.exitCode +
        '; ' +
        (errors[0]?.message || result.stderr || 'stdout differs'),
  };
}
