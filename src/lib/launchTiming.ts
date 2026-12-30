/** How the launch dialog waits for Deadlock's process to appear: how often it
 *  looks, after which time it says that this takes long, and when it stops
 *  looking. `askMs`: Steam installs something for that long, so Windows is
 *  probably asking for permission. An object rather than constants, so the UI
 *  preview (the mock backend) can shorten the wait for its checks. `mapMs` is
 *  how long it looks for a map's address once the game is open, and `lookMs`
 *  how long a launch waits for the look at the mods after an update. */
export const launchTiming = { waitMs: 120_000, giveUpMs: 1_200_000, askMs: 5000, pollMs: 1500, mapMs: 300_000, lookMs: 45_000 };

/** How often the interface asks whether Deadlock is running: the title bar
 *  shows Stop game instead of the launch buttons while it does. 0 = never. */
export const gameWatch = { everyMs: 4000 };

/** A command that has not answered after this time may never do so: the log gets a line. */
export const commandWatch = { waitingMs: 10_000 };
