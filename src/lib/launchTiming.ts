/** How long the launch dialog waits for Deadlock's process to appear, and how
 *  often it looks. An object rather than constants, so the UI preview (the
 *  mock backend) can shorten the wait for its checks. */
export const launchTiming = { waitMs: 120_000, pollMs: 1500 };
