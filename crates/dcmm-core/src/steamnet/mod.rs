//! Speaking to Steam and to Deadlock's servers as a client of its own, for
//! the one thing no web page offers: the player's own matches with the keys
//! to their data. What is said is here; the line itself is the shell's part.
//!
//! 1. [`Steam's servers`](messages::servers) are asked for by an ordinary
//!    request; the connection is a WebSocket.
//! 2. [`messages::start_login`] gives a link that is shown as a QR code. The
//!    player scans it with the Steam app on the phone and allows it there;
//!    [`messages::ask_login`] then gives a token. DCMM never sees a password.
//! 3. With the token [`messages::log_on`] opens a session. It does not touch
//!    the one of the Steam client on the same PC.
//! 4. Deadlock's servers answer only somebody who plays: [`messages::playing`]
//!    says so for the seconds it takes, [`messages::greet_game`] opens the
//!    conversation, and then matches and keys can be asked for.

pub mod messages;
pub mod wire;
