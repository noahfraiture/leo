use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

/// Durably publish a fully written temporary file in the destination directory.
pub fn publish(mut temporary: NamedTempFile, path: &Path, replace: bool) -> io::Result<()> {
    temporary.flush()?;
    temporary.as_file().sync_all()?;
    if replace {
        temporary.persist(path).map_err(|error| error.error)?;
    } else {
        temporary
            .persist_noclobber(path)
            .map_err(|error| error.error)?;
    }
    File::open(path.parent().unwrap_or_else(|| Path::new(".")))?.sync_all()
}
