use std::fmt;

use crate::command::ExecResult;

/// The result of a call to the SDK.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Why a call failed.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Error {
    /// The API, the sandbox's node or the SDK refused or could not complete the call.
    Isles(IslesError),
    /// A command ran and failed.
    Exec(Box<ExecError>),
}

/// An error from the API, a node or the SDK. `code` is stable, and the message is for people.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct IslesError {
    /// A stable error code, such as `not_found`. They are listed at <https://docs.isles.sh/errors>.
    pub code: String,
    pub message: String,
    /// The HTTP status, or 0 if no response arrived.
    pub status: u16,
    pub request_id: Option<String>,
    /// Seconds to wait before another try.
    pub retry_after: Option<u64>,
    /// The organization's units limit, on an error at that limit.
    pub units_limit: Option<i64>,
}

/// A command exited with a non-zero status, was killed by a signal or timed out.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ExecError {
    /// The script that ran, or the arguments joined by spaces.
    pub command: String,
    pub result: ExecResult,
    /// True if the command reached its time limit.
    pub timed_out: bool,
    pub(crate) reason: String,
}

impl Error {
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Self {
        Self::refused(code, message, 0)
    }

    pub(crate) fn refused(code: &str, message: impl Into<String>, status: u16) -> Self {
        Self::Isles(IslesError {
            code: code.into(),
            message: message.into(),
            status,
            ..IslesError::default()
        })
    }

    pub(crate) fn lost() -> Self {
        Self::new("unreachable", "lost the connection to the sandbox's node")
    }

    /// The stable error code, such as `not_found`, or `command_failed` for a command that ran and failed.
    pub fn code(&self) -> &str {
        match self {
            Self::Isles(error) => &error.code,
            Self::Exec(_) => "command_failed",
        }
    }

    /// The HTTP status, or 0 if no response arrived.
    pub fn status(&self) -> u16 {
        match self {
            Self::Isles(error) => error.status,
            Self::Exec(_) => 0,
        }
    }

    /// The failed command's details, if a command ran and failed.
    pub fn exec(&self) -> Option<&ExecError> {
        match self {
            Self::Isles(_) => None,
            Self::Exec(error) => Some(error),
        }
    }
}

impl ExecError {
    pub fn code(&self) -> i32 {
        self.result.code
    }

    pub fn signal(&self) -> i32 {
        self.result.signal
    }

    pub fn stdout(&self) -> &str {
        &self.result.stdout
    }

    pub fn stderr(&self) -> &str {
        &self.result.stderr
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Isles(error) => error.fmt(f),
            Self::Exec(error) => error.fmt(f),
        }
    }
}

impl fmt::Display for IslesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.command, self.reason)?;
        let stderr = self.result.stderr.trim();
        if stderr.is_empty() {
            return Ok(());
        }
        let start = stderr.char_indices().rev().nth(1999).map_or(0, |(at, _)| at);
        write!(f, ": {}", &stderr[start..])
    }
}

impl std::error::Error for Error {}
impl std::error::Error for IslesError {}
impl std::error::Error for ExecError {}
