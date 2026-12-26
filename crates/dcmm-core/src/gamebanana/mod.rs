//! GameBanana API v11: request URLs and response parsing.
//!
//! Nothing here performs network I/O; the GUI layer fetches the JSON and
//! hands it to these functions, which keeps the parsing unit-testable.

mod addresses;
mod data;
mod links;
mod read;
mod scan;
#[cfg(test)]
mod tests;

pub use addresses::*;
pub use data::*;
pub use links::*;
pub use read::*;
pub use scan::*;
