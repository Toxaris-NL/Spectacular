use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
    str::Utf8Error,
};

use spectacular_core::input_queue::{validate_text, InputError};

#[derive(Debug, PartialEq, Eq)]
pub enum ImportedFile {
    BasicListing(String),
}

#[derive(Debug)]
pub enum FileImportError {
    Read { path: PathBuf, source: io::Error },
    MissingExtension,
    UnsupportedExtension(String),
    InvalidUtf8(Utf8Error),
    InvalidLineEnding,
    UnsupportedInput(InputError),
}

impl fmt::Display for FileImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(formatter, "could not read {}: {source}", path.display())
            }
            Self::MissingExtension => formatter.write_str("file has no supported extension"),
            Self::UnsupportedExtension(extension) => {
                write!(formatter, "unsupported file extension `.{extension}`")
            }
            Self::InvalidUtf8(source) => write!(formatter, "BASIC listing is not UTF-8: {source}"),
            Self::InvalidLineEnding => {
                formatter.write_str("BASIC listing contains an unsupported carriage return")
            }
            Self::UnsupportedInput(source) => {
                write!(formatter, "BASIC listing cannot be typed: {source}")
            }
        }
    }
}

impl Error for FileImportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::InvalidUtf8(source) => Some(source),
            Self::UnsupportedInput(source) => Some(source),
            Self::MissingExtension | Self::UnsupportedExtension(_) | Self::InvalidLineEnding => {
                None
            }
        }
    }
}

/// Reads and parses a selected UTF-8 BASIC listing file.
pub fn load_file(path: &Path) -> Result<ImportedFile, FileImportError> {
    let data = fs::read(path).map_err(|source| FileImportError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    parse_contents(path, &data)
}

/// Parses file contents according to the selected path's extension.
pub fn parse_contents(path: &Path, data: &[u8]) -> Result<ImportedFile, FileImportError> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or(FileImportError::MissingExtension)?;

    if !extension.eq_ignore_ascii_case("txt") {
        return Err(FileImportError::UnsupportedExtension(extension.to_owned()));
    }

    let listing = std::str::from_utf8(data).map_err(FileImportError::InvalidUtf8)?;
    let mut listing = listing.replace("\r\n", "\n");
    if listing.contains('\r') {
        return Err(FileImportError::InvalidLineEnding);
    }
    if !listing.is_empty() && !listing.ends_with('\n') {
        listing.push('\n');
    }
    validate_text(&listing).map_err(FileImportError::UnsupportedInput)?;
    Ok(ImportedFile::BasicListing(listing))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_line_endings_and_submits_a_final_unterminated_line() {
        let imported = parse_contents(Path::new("listing.TXT"), b"10 PRINT \"HI\"\r\nRUN")
            .expect("parse BASIC listing");

        assert_eq!(
            imported,
            ImportedFile::BasicListing("10 PRINT \"HI\"\nRUN\n".to_owned())
        );
    }

    #[test]
    fn rejects_invalid_text_before_it_can_be_queued() {
        assert!(matches!(
            parse_contents(Path::new("listing.txt"), b"10 PRINT \"bad \xFF\""),
            Err(FileImportError::InvalidUtf8(_))
        ));
        assert!(matches!(
            parse_contents(Path::new("listing.txt"), "10 PRINT \"€\"".as_bytes()),
            Err(FileImportError::UnsupportedInput(
                InputError::UnsupportedCharacter('€')
            ))
        ));
        assert!(matches!(
            parse_contents(Path::new("listing.txt"), b"10 PRINT\r10"),
            Err(FileImportError::InvalidLineEnding)
        ));
    }

    #[test]
    fn rejects_unsupported_file_extensions() {
        for path in ["program.tap", "game.sna", "game.z80"] {
            let extension = Path::new(path)
                .extension()
                .and_then(|extension| extension.to_str())
                .expect("test path has an extension");
            assert!(matches!(
                parse_contents(Path::new(path), &[]),
                Err(FileImportError::UnsupportedExtension(actual)) if actual == extension
            ));
        }
    }
}
