# text-io Specification

## Purpose
Stream input into the machine and read output back as text and images.

## Requirements

### Requirement: Typed input
`type_text` SHALL feed text to the keyboard matrix with frame-based timing and automatic shifts.

#### Scenario: BASIC line
- **WHEN** `10 PRINT "HI"` followed by ENTER is typed at the BASIC prompt (with K-mode keyword entry rules)
- **THEN** the program line appears in the listing

### Requirement: Print capture
The system SHALL capture characters sent through `RST 0x10` into a text buffer, with control codes preserved or decoded as an option.

#### Scenario: Adventure output
- **WHEN** a program prints text
- **THEN** the captured text equals what the program printed, in order

### Requirement: Grid text from screen
The system SHALL convert the screen to text by matching each 8x8 cell to the active font (ROM font or CHARS), returning unknown cells as a placeholder.

#### Scenario: Boot screen
- **WHEN** the boot screen is converted
- **THEN** the copyright line text is returned exactly

### Requirement: OCR fallback
An OCR backend SHALL be available behind a cargo feature for non-grid text, scaling the image first.

#### Scenario: Feature off
- **WHEN** built without the feature and OCR is requested
- **THEN** an "unsupported" error is returned

### Requirement: Image output
The system SHALL export the screen as SCR, PNG, JPG and GIF (animated recording with frame skipping), with the border optional and scale configurable.

#### Scenario: GIF
- **WHEN** a recording of 100 frames at every 2nd frame is requested
- **THEN** a GIF of 50 frames is produced
