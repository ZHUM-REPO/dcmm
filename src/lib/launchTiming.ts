/** How long the launch dialog waits for Deadlock's process to appear, and how
 *  often it looks. An object rather than constants, so the UI preview (the
 *  mock backend) can shorten the wait for its checks. */
export const launchTiming = { waitMs: 120_000, pollMs: 1500 };

/** How often the interface asks whether Deadlock is running. 0 = never:
 *  nothing in the interface depends on the answer yet ("Stop game" will). */
export const gameWatch = { everyMs: 0 };
