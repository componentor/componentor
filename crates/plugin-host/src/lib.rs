//! The plugin host (Decisions 12, 26 and 27).
//!
//! It runs sandboxed WebAssembly plugins and enforces their permission manifests. It has two
//! backends that must behave the same: Wasmtime on native targets, and the browser's own
//! WebAssembly engine in the browser. iOS builds can switch plugins off with
//! `COMPONENTOR_PLUGINS=off`.
//!
//! Built in piece 9 (the plugin sandbox). This crate only reserves the boundary.
