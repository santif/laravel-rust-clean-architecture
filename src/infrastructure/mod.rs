//! The adapters behind the ports of the application, and the records they read and write.

pub mod claims;
pub mod clock;
pub mod events;
pub mod exchange_rates;
mod services;
pub mod users;

pub use services::register;
