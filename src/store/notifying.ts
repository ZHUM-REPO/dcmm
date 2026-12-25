// Messages for somebody who looks at another window.

import { api } from "../lib/api";
import { logger } from "../lib/log";
import { gathered, type Notice } from "../lib/telling";

/** What came up while Deadlock runs. */
const waiting: Notice[] = [];

export function notify({ title, body }: { title: string; body: string }): void {
  // A message about it would be the next one that nobody sees.
  void api.notify(title, body).catch((error) => logger.warn("a notification could not be shown", error));
}

export const keepForLater = (notice: Notice): void => {
  if (!waiting.some((w) => w.text === notice.text)) waiting.push(notice);
};

/** The game is over: everything in one, unless the player looks at DCMM already. */
export function tellWhatWaited(): void {
  const notices = waiting.splice(0);
  if (notices.length === 0) return;
  logger.info(`notifications: ${notices.length} waited for the end of the game`);
  if (!document.hasFocus()) notify(gathered(notices));
}

/** Runs `then` once DCMM's window is in front: now, or when somebody comes back to it. */
export function whenLookedAt(then: () => void): void {
  if (document.hasFocus()) {
    then();
    return;
  }
  const back = () => {
    window.removeEventListener("focus", back);
    window.removeEventListener("pointerdown", back);
    then();
  };
  window.addEventListener("focus", back);
  window.addEventListener("pointerdown", back);
}
