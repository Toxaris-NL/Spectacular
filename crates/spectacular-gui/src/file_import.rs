use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
    str::Utf8Error,
};

use spectacular_control::session::{
    read_snapshot_file, read_tape_file, SnapshotFileError, SnapshotFormat, TapeFileError,
};
use spectacular_core::formats::{snapshot::Snapshot, tap};
use spectacular_core::input_queue::{validate_text, InputError};

#[derive(Debug, PartialEq, Eq)]
pub enum ImportedFile {
    BasicListing(String),
    Snapshot(Snapshot),
    Tape(tap::Tape),
}

#[derive(Debug)]
pub enum FileImportError {
    Snapshot(SnapshotFileError),
    Tape(TapeFileError),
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
            Self::Snapshot(error) => write!(formatter, "{error}"),
            Self::Tape(error) => write!(formatter, "{error}"),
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
            Self::Snapshot(error) => Some(error),
            Self::Tape(error) => Some(error),
            Self::Read { source, .. } => Some(source),
            Self::InvalidUtf8(source) => Some(source),
            Self::UnsupportedInput(source) => Some(source),
            Self::MissingExtension | Self::UnsupportedExtension(_) | Self::InvalidLineEnding => {
                None
            }
        }
    }
}

fn snapshot_format(path: &Path) -> Option<SnapshotFormat> {
    match path.extension()?.to_str()? {
        extension if extension.eq_ignore_ascii_case("sna") => Some(SnapshotFormat::Sna),
        extension if extension.eq_ignore_ascii_case("z80") => Some(SnapshotFormat::Z80),
        _ => None,
    }
}

fn is_tap(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("tap"))
}

/// Reads a BASIC listing, bounded binary snapshot or bounded TAP.
pub fn load_file(path: &Path) -> Result<ImportedFile, FileImportError> {
    if is_tap(path) {
        return read_tape_file(path)
            .map(ImportedFile::Tape)
            .map_err(FileImportError::Tape);
    }
    if let Some(format) = snapshot_format(path) {
        return read_snapshot_file(path, format)
            .map(ImportedFile::Snapshot)
            .map_err(FileImportError::Snapshot);
    }
    let data = fs::read(path).map_err(|source| FileImportError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    parse_contents(path, &data)
}

/// Parses file contents according to the selected path's extension.
pub fn parse_contents(path: &Path, data: &[u8]) -> Result<ImportedFile, FileImportError> {
    if is_tap(path) {
        return tap::read(data).map(ImportedFile::Tape).map_err(|source| {
            FileImportError::Tape(TapeFileError::Format {
                path: path.to_path_buf(),
                source,
            })
        });
    }
    if let Some(format) = snapshot_format(path) {
        return format
            .decode(data)
            .map(ImportedFile::Snapshot)
            .map_err(|source| {
                FileImportError::Snapshot(SnapshotFileError::Format {
                    path: path.to_path_buf(),
                    source,
                })
            });
    }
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
    use spectacular_core::formats::{sna, snapshot::Snapshot, z80};

    #[test]
    fn tap_extensions_dispatch_binary_blocks_and_keep_path_aware_errors() {
        let path = Path::new("program.TaP");
        let ImportedFile::Tape(tape) = parse_contents(path, &[3, 0, 0xFF, 0x42, 0xBD]).unwrap()
        else {
            panic!("expected binary tape");
        };
        assert_eq!(tape.blocks()[0].raw(), &[0xFF, 0x42, 0xBD]);
        let error = parse_contents(path, &[3, 0, 0xFF]).unwrap_err();
        assert!(matches!(error, FileImportError::Tape(_)));
        assert!(error.to_string().contains("program.TaP"));
    }

    #[test]
    fn snapshot_extensions_dispatch_binary_data_without_utf8_decoding() {
        let mut state = Snapshot::default();
        state.regs.sp = 0xFF00;
        state.regs.pc = 0x8000;
        state.ram[0] = 255;
        for (path, bytes) in [
            ("game.SnA", sna::write(&state).unwrap()),
            ("game.Z80", z80::write(&state).unwrap()),
        ] {
            let ImportedFile::Snapshot(imported) = parse_contents(Path::new(path), &bytes).unwrap()
            else {
                panic!("expected binary snapshot");
            };
            assert_eq!(imported.regs.pc, 0x8000);
            assert_eq!(imported.ram[0], 255);
            assert!(matches!(
                parse_contents(Path::new(path), &[0xFF; 20]),
                Err(FileImportError::Snapshot(_))
            ));
        }
    }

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
        for path in ["program.tzx", "game.szx"] {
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
