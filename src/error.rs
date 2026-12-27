use reqwest::StatusCode;
use std::fmt;
/// Recognized machine-readable error codes. Unknown server text is discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ApiCode {
    /// Invalid input.
    InvalidArgument,
    /// Invalid OAuth request.
    InvalidRequest,
    /// Client credentials rejected.
    InvalidClient,
    /// Invalid OAuth grant.
    InvalidGrant,
    /// Unsupported grant type.
    UnsupportedGrantType,
    /// Invalid scope.
    InvalidScope,
    /// Invalid or missing authentication.
    Unauthenticated,
    /// Insufficient permission.
    PermissionDenied,
    /// Resource was not found.
    NotFound,
    /// Rate limit reached.
    ResourceExhausted,
    /// OAuth rate limit reached.
    SlowDown,
    /// Service unavailable.
    Unavailable,
    /// Unexpected server error.
    Internal,
    /// Server deadline elapsed.
    DeadlineExceeded,
}

/// Selected metadata from a failed request. Debug output omits the request ID.
#[derive(Clone, Default)]
pub struct Diagnostics {
    pub(crate) request_id: Option<String>,
    pub(crate) code: Option<ApiCode>,
}
impl fmt::Debug for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Diagnostics")
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

/// Failures omit request URLs, tokens and response bodies.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Error {
    /// A required environment variable is missing or not valid UTF-8.
    Environment(&'static str),
    /// No credentials configured for this API.
    Unconfigured(&'static str),
    /// The server repeated a continuation token.
    PaginationLoop,
    /// No resource matched the exact name, title or field identifier.
    NotFound,
    /// More than one resource matched. Use a unique ID instead.
    Ambiguous,
    /// The requested field exists but has no value.
    MissingValue,
    /// Expected a field reference with a vault, item, optional section and field.
    InvalidReference,
    /// The API returned a different resource or a title changed during lookup.
    LookupMismatch,
    /// The server URL is invalid or uses insecure remote HTTP.
    InvalidHost,
    /// The token is empty or contains invalid characters.
    InvalidToken,
    /// The build did not include the pinned service account core.
    CoreUnavailable,
    /// The embedded core trapped or rejected the operation.
    CoreFailed,
    /// Multiple secret backends were configured without an explicit selection.
    AmbiguousBackend,
    /// The CLI could not be started or its output could not be read.
    CliUnavailable,
    /// The CLI returned a failure status. Standard error is suppressed.
    CliFailed(Option<i32>),
    /// A configuration name is invalid or duplicated, or the value contains NUL.
    InvalidConfig,
    /// A resource ID is empty or contains unsupported characters.
    InvalidId,
    /// The HTTP client could not send the request or read the response.
    Transport,
    /// The server returned a non-success status.
    Http {
        /// Response status.
        status: StatusCode,
        /// Sanitized diagnostic fields.
        diagnostics: Diagnostics,
        /// Server-provided delay in seconds, if available.
        retry_after: Option<std::time::Duration>,
    },
    /// The response does not match the expected schema.
    Decode,
    /// A downstream writer failed during an attachment download.
    Write(std::io::ErrorKind),
    /// The request exceeded the time limit.
    Timeout,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Environment(key) => return write!(f, "missing or invalid {key}"),
            Self::Unconfigured(api) => return write!(f, "no credentials configured for {api}"),
            Self::PaginationLoop => "repeated pagination token",
            Self::NotFound => "no matching resource",
            Self::Ambiguous => "multiple matches, use a unique ID",
            Self::MissingValue => "field has no value",
            Self::InvalidReference => "invalid or unsupported secret reference",
            Self::LookupMismatch => "API response does not match the requested resource",
            Self::InvalidHost => "expected an HTTPS 1Password URL or loopback HTTP URL",
            Self::InvalidToken => "invalid 1Password token",
            Self::CoreUnavailable => "service account core missing at build time",
            Self::CoreFailed => "service account operation failed",
            Self::AmbiguousBackend => "select Connect or a service account explicitly",
            Self::CliUnavailable => "1Password CLI unavailable",
            Self::CliFailed(_) => "1Password CLI request failed",
            Self::InvalidConfig => "invalid secret configuration",
            Self::InvalidId => "invalid 1Password resource ID",
            Self::Transport => "1Password transport failure",
            Self::Http { status, .. } => return write!(f, "1Password returned HTTP {status}"),
            Self::Decode => "unexpected 1Password response",
            Self::Write(kind) => return write!(f, "attachment write failed ({kind})"),
            Self::Timeout => "1Password request timed out",
        })
    }
}

impl std::error::Error for Error {}

impl Error {
    /// Server request identifier, if supplied in a recognized header.
    pub fn request_id(&self) -> Option<&str> {
        match self {
            Self::Http { diagnostics, .. } => diagnostics.request_id.as_deref(),
            _ => None,
        }
    }
    /// Recognized API error code. Use status as the primary signal.
    pub fn api_code(&self) -> Option<ApiCode> {
        match self {
            Self::Http { diagnostics, .. } => diagnostics.code,
            _ => None,
        }
    }
    /// Delay indicated by the Retry-After header.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        match self {
            Self::Http { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
    /// HTTP status, if the server returned a non-success response.
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Http { status, .. } => Some(*status),
            _ => None,
        }
    }
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else if error.is_decode() {
            Self::Decode
        } else {
            Self::Transport
        }
    }
}
