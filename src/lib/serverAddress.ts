/** A server behind Steam's relays: `[A:1:3481551874:53236]`, which is another
 *  one after every start of the server, or `[G:1:12345678]`, which stays. The
 *  same rule as in the backend, which has the last word. */
export const isRelay = (address: string): boolean => /^\[(A(:\d{1,10}){3}|G(:\d{1,10}){2})\]$/.test(address);

/** The address of a server's card: a small file on the web that says where
 *  the server is now. */
export const isCard = (address: string | undefined): boolean => /^https?:\/\//i.test(address ?? "");

/** Whether a card lies on a page of GitHub that only those find who have its
 *  address. That can stand without its beginning, as browsers show it. */
export const isSecretPage = (address: string): boolean => /^(https?:\/\/)?gist\.github(usercontent)?\.com\//i.test(address);

/** The address of a card as the list shows it: screens are shared, and whoever
 *  has the one of a secret page has the server. */
export const shownCard = (address: string): string => (isSecretPage(address) ? "A secret page on gist.github.com" : address);

/** The address in what somebody typed or pasted: friends send each other the
 *  command for the game's console. */
export const bareAddress = (text: string): string => text.trim().replace(/^connect\s+/i, "");
