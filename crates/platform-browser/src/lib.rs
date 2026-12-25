//! Browser adapters (Decisions 11, 12 and 14).
//!
//! The adapters that let Componentor run in a browser tab: a Service Worker as the HTTP layer,
//! SQLite stored in OPFS (the browser's private file storage), and the browser's own crypto.
//!
//! This crate only reserves the boundary.
