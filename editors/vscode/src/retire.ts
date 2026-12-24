// Letting go of a language client that is being replaced. Pure of VS Code.

export interface Retiring {
  stop(timeout: number): Promise<void>;
  dispose(): Promise<void>;
}

/**
 * Stops and disposes `client`. A client that failed to start, or is still restarting after a
 * crash, refuses both: that is reported to `warn` and does not stop its successor from starting.
 */
export async function retire(client: Retiring, warn: (message: string) => void): Promise<void> {
  for (const step of [() => client.stop(5000), () => client.dispose()]) {
    try {
      await step();
    } catch (error) {
      warn(`stopping jailsp: ${String(error)}`);
    }
  }
}
