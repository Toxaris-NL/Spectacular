//! Control layer. Milestone 12 (and used earlier by the CLI/GUI): `Command`/`Reply` types,
//! the session thread that owns the `Machine`, and the JSON-RPC server (stdio + localhost TCP).
//! Protocol: docs/reference/control-api.md

pub mod config;
pub mod host_keyboard;
pub mod rom;
pub mod screenshot;
pub mod session;
