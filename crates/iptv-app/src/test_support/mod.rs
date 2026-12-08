//! Mounts the application’s synthetic page fixtures and shared test guards.

#[cfg(test)]
pub(crate) mod headless;
#[cfg(feature = "test-support")]
pub(crate) mod pages;
pub mod panic_guard;
