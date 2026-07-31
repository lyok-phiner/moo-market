//! Repository-native diagnostic command infrastructure.
//! Production modules may not depend on this module.

pub mod command;
pub mod exit;
pub mod output;
pub mod services;

pub use command::{parse, Command, GlobalOptions, ProbeTarget};
pub use exit::DiagnosticExitCode;
pub use output::{DiagnosticError, DiagnosticResult, DiagnosticStatus};
