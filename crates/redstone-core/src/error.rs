use crate::math::{BlockPos, WorldBounds};
use crate::module::ValidationError;
use crate::observe::InstancePath;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("position {pos:?} is outside world bounds {bounds:?}")]
    OutOfBounds { pos: BlockPos, bounds: WorldBounds },

    #[error("block at {pos:?} is not a container")]
    NotAContainer { pos: BlockPos },

    #[error("subworld path {0:?} not found")]
    SubWorldNotFound(InstancePath),

    #[error("block at {pos:?} does not support interaction {action}")]
    InvalidInteraction { pos: BlockPos, action: &'static str },

    #[error("native module factory '{0}' is not registered")]
    NativeTypeNotFound(String),

    #[error("project validation failed: {0:?}")]
    ValidationFailed(Vec<ValidationError>),

    #[error("native module error: {0}")]
    NativeError(String),

    #[error("module '{0}' not found in project library")]
    ModuleNotFound(String),

    #[error("module '{0}' already exists in target project")]
    ModuleAlreadyExists(String),

    #[error("snapshot restore mismatch: {reason}")]
    SnapshotMismatch { reason: String },

    #[error("unsupported project schema version {found} (supported: {supported})")]
    UnsupportedSchemaVersion { found: u32, supported: u32 },

    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
}
