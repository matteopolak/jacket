// When a newer Jacket release exists, jailsp tells the client once per session. The extension
// sets `initializationOptions.handlesUpdates`, so jailsp sends `jai/updateAvailable` instead of
// its own `window/showMessage`, and this module words it: how to update depends on where the
// server came from. It does not import `vscode`, so it runs in the unit tests.

/** The params of `jai/updateAvailable`. */
export interface UpdateAvailable {
  /** The newest release, such as `0.43.0`. */
  latest: string;
  /** The version of the running server. */
  current: string;
  /** jailsp's own text, for a client that has nothing better to say. */
  message: string;
}

/** Where discovery found the server (`findServer`'s `source`). */
export type ServerSource = "setting" | "path" | "toolchain" | (string & {});

/** The command that updates a toolchain the extension did not download. */
export const UPGRADE_COMMAND = "jacket upgrade";

/** What to show for an update: the text, and the command to offer copying when there is one. */
export interface Offer {
  text: string;
  command?: string;
}

/**
 * The offer for `update` when the server came from `source`. The downloaded toolchain is the
 * release this extension pins, so it moves with the extension; the others are installed by the
 * user, and `jacket upgrade` replaces them.
 */
export function offerFor(update: UpdateAvailable, source: ServerSource): Offer {
  if (source === "toolchain") {
    return {
      text: `Jacket: Jacket ${update.latest} is available (the downloaded toolchain is ${update.current}). Update the Jai extension to get it.`,
    };
  }
  return { text: `Jacket: ${update.message}`, command: UPGRADE_COMMAND };
}

/** Remembers the versions already offered, so restarting the server does not offer one again. */
export class OfferedUpdates {
  private offered = new Set<string>();

  /** Whether `update` is new to the user; marks it offered. */
  first(update: UpdateAvailable): boolean {
    if (this.offered.has(update.latest)) return false;
    this.offered.add(update.latest);
    return true;
  }
}
