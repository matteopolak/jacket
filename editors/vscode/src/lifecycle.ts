// The queue that configuration sends and server replacements share: a send must finish before its
// client stops, and overlapping restarts must never create competing clients. It does not import
// `vscode`, so it runs in the unit tests.

export class Lifecycle {
  private last: Promise<void> = Promise.resolve();

  constructor(private readonly failed: (error: unknown) => void) {}

  /** Runs `action` once everything scheduled before it has finished. */
  schedule(action: () => Promise<void>): Promise<void> {
    this.last = this.last.then(action).catch(this.failed);
    return this.last;
  }

  /**
   * Waits for `question` outside the queue and hands `answered` what it gave, if anything. A
   * queued action must not await a question: nobody may answer it, and an answer that restarts
   * the server would wait for the action that waits for it.
   */
  ask<T>(question: Promise<T | undefined>, answered: (answer: T) => Promise<void>): void {
    void question.then((answer) => (answer === undefined ? undefined : answered(answer))).catch(this.failed);
  }
}
