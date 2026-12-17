#[derive(Debug, thiserror::Error)]
pub enum AndroidError {
    #[error("the activity or the Java VM is not available")]
    NoActivity,
    #[error("Java call failed: {0}")]
    Java(#[from] jni::errors::Error),
    #[error("Android has no {0} for this")]
    Unavailable(&'static str),
}
