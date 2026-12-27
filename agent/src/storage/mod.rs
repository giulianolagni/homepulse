//! Persistence.

pub mod sqlite;

pub use sqlite::{AuditRecord, HistoryWindow, Store, StoreResult};
