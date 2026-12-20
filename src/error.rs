use thiserror::Error;

/// Canonical exit codes for the `pi-flow` CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Ok = 0,
    RuntimeOrPolicy = 1,
    UsageOrConfig = 2,
}

#[derive(Debug, Error)]
pub enum FlowError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("usage error: {0}")]
    Usage(String),

    #[error("runner error: {0}")]
    Runner(String),

    #[error("policy denied by Harriet: {0}")]
    PolicyDenied(String),

    #[error("workflow stalled: task count did not decrease")]
    Stalled,

    #[error("budget exceeded: {0}")]
    BudgetExceeded(String),

    #[error("integration error ({0}): {1}")]
    Integration(&'static str, String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl FlowError {
    pub fn exit_code(&self) -> ExitCode {
        match self {
            FlowError::Config(_) | FlowError::Usage(_) => ExitCode::UsageOrConfig,
            FlowError::Runner(_)
            | FlowError::PolicyDenied(_)
            | FlowError::Stalled
            | FlowError::BudgetExceeded(_)
            | FlowError::Integration(_, _)
            | FlowError::Io(_) => ExitCode::RuntimeOrPolicy,
        }
    }
}
