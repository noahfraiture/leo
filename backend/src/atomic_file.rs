use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

/// A bare filename has an empty parent in Rust, but directory operations need ".".
pub fn parent_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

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
    File::open(parent_directory(path))?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publishes_a_filename_in_the_working_directory() {
        let destination = NamedTempFile::new_in(".").unwrap();
        let name = Path::new(destination.path().file_name().unwrap());
        let mut temporary = NamedTempFile::new_in(".").unwrap();
        temporary.write_all(b"checkpoint").unwrap();

        publish(temporary, name, true).unwrap();
        assert_eq!(std::fs::read(destination.path()).unwrap(), b"checkpoint");
    }
}
