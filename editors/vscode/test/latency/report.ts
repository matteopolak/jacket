/** The sample at `fraction` of the way through the sorted `samples`. */
export function percentile(samples: number[], fraction: number): number {
  const sorted = samples.toSorted((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * fraction))];
}

/** A markdown table of the 50th, 95th and 99th percentile and the slowest sample of each action, in milliseconds. */
export function table(times: Record<string, number[]>): string {
  const rows = Object.entries(times).map(
    ([action, samples]) =>
      `| ${action} | ${percentile(samples, 0.5).toFixed(1)} | ${percentile(samples, 0.95).toFixed(1)} | ${percentile(samples, 0.99).toFixed(1)} | ${Math.max(...samples).toFixed(1)} |`,
  );
  return ["| action | p50 ms | p95 ms | p99 ms | max ms |", "|---|---:|---:|---:|---:|", ...rows].join("\n");
}
