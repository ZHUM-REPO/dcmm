/** How long the launch dialog waits for Deadlock's process to appear, and how
 *  often it looks. An object rather than constants, so the UI preview (the
 *  mock backend) can shorten the wait for its checks. `mapMs` is how long it
 *  looks for a map's address once the game is open. */
export const launchTiming = { waitMs: 120_000, pollMs: 1500, mapMs: 300_000 };

/** How often the interface asks whether Deadlock is running: the title bar
 *  shows Stop game instead of the launch buttons while it does. 0 = never. */
export const gameWatch = { everyMs: 4000 };
