//! Domain layer.
//!
//! This crate is intentionally free of I/O, databases, UI toolkits and
//! runtime-specific code. It contains:
//!
//! * entities and value objects,
//! * business rules (schedules, streaks, validation),
//! * repository and service *ports* (traits) used by the application layer.
//!
//! Dependencies point inwards: every other crate may depend on this crate,
//! but this crate never depends on them.

// Hex colour literals (0xRRGGBB) are grouped by colour, not by digit count.
#![allow(clippy::unreadable_literal)]

pub mod days;
pub mod error;
pub mod habit;
// `HabitChange` lives next to the habit entity; re-exported at the crate root
// below for convenience.
pub mod habit_entry;
pub mod ids;
pub mod journal;
pub mod notification;
pub mod palette;
pub mod ports;
pub mod range;
pub mod settings;
pub mod sleep;
pub mod streak;
pub mod time_entry;
pub mod values;

pub use error::{DomainError, RepositoryError};
