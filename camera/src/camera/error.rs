use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub(crate) enum OutOfRange {
    #[error("rpan must be between -360 and 360")]
    Pan,
    #[error("rtilt must be between -360 and 360")]
    Tilt,
    #[error("rzoom must be between -9999 and 9999")]
    Zoom,
}
