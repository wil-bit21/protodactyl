use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    Usage,
    NoProject,
    ProjectExists,
    ParseError,
    InvalidId,
    InvalidProperty,
    InvalidValue,
    InvalidOverride,
    ScreenNotFound,
    StateNotFound,
    NodeNotFound,
    TokenNotFound,
    ComponentNotFound,
    DeviceNotFound,
    DuplicateId,
    Referenced,
    ValidationFailed,
    DiffsFound,
    CaptureFailed,
    RevConflict,
    Io,
    Internal,
}

impl ErrorCode {
    pub fn exit_code(self) -> i32 {
        match self {
            ErrorCode::Usage | ErrorCode::NoProject | ErrorCode::ProjectExists => 1,
            ErrorCode::DiffsFound => 3,
            ErrorCode::CaptureFailed => 4,
            ErrorCode::RevConflict => 5,
            ErrorCode::Io | ErrorCode::Internal => 10,
            ErrorCode::ParseError
            | ErrorCode::InvalidId
            | ErrorCode::InvalidProperty
            | ErrorCode::InvalidValue
            | ErrorCode::InvalidOverride
            | ErrorCode::ScreenNotFound
            | ErrorCode::StateNotFound
            | ErrorCode::NodeNotFound
            | ErrorCode::TokenNotFound
            | ErrorCode::ComponentNotFound
            | ErrorCode::DeviceNotFound
            | ErrorCode::DuplicateId
            | ErrorCode::Referenced
            | ErrorCode::ValidationFailed => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct ProtodactylError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl ProtodactylError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: None,
            details: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}

pub type Result<T> = std::result::Result<T, ProtodactylError>;
