//! One window per data folder, and never one CLI.
//!
//! The advisory lock, the wake flag and the “another window is already open” verdict
//! are `vn_platform::instance`. The one rule that mattered — `try_lock_exclusive`
//! returning `Ok(false)` means *held*, not success — is tested there, once, for every
//! application in the suite.

pub use vn_platform::instance::{InstanceGuard, LockError, request_wake, take_wake};
