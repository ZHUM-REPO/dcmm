/** A server behind Steam's relays: `[A:1:3481551874:53236]`, which is another
 *  one after every start of the server, or `[G:1:12345678]`, which stays. The
 *  same rule as in the backend, which has the last word. */
export const isRelay = (address: string): boolean => /^\[(A(:\d{1,10}){3}|G(:\d{1,10}){2})\]$/.test(address);

/** The address of a server's card: a small file on the web that says where
 *  the server is now. */
export const isCard = (address: string | undefined): boolean => /^https?:\/\//i.test(address ?? "");

/** The address in what somebody typed or pasted: friends send each other the
 *  command for the game's console. */
export const bareAddress = (text: string): string => text.trim().replace(/^connect\s+/i, "");
