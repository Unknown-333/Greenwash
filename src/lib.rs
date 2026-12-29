//! greenwash: catch changes that make a test suite check less.
//! Deterministic: no LLM, no network, never runs the code it reads.

pub mod agents;
pub mod analyze;
pub mod config;
pub mod extract_java;
pub mod extract_go;
pub mod extract_js;
pub mod extract_py;
pub mod extract_rust;
pub mod fakes;
pub mod fixture;
pub mod flaky;
pub mod git;
pub mod helpers;
pub mod hooks;
pub mod lang;
pub mod locals;
pub mod mocks;
pub mod model;
pub mod presence;
pub mod report;
pub mod scan;
pub mod settings;
pub mod snapshots;
pub mod suite;
pub mod verify;
