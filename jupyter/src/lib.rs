//! Independent components of the rnx Jupyter kernel (record 0047).
pub mod connection;
#[cfg(target_os = "linux")]
pub mod containment;
pub mod html;
#[cfg(target_os = "linux")]
mod image;
#[cfg(target_os = "linux")]
pub mod kernel;
pub mod streams;
pub mod transport;
pub mod wire;
#[cfg(target_os = "linux")]
pub mod worker;

pub mod install;

pub mod engine;
#[path = "../../src/kernel_name.rs"]
mod kernel_name;
