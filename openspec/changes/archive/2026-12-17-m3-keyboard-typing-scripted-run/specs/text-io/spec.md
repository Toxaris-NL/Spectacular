# Spec Delta

## ADDED Requirements

### Requirement: Headless scripted typing
The `spectacular run` command SHALL accept `--type <text>`, enqueue the text as keyboard input, and treat each literal `\n` escape in the argument as ENTER.

#### Scenario: Run a typed BASIC program
- **WHEN** `spectacular run --type '10 PRINT "HI"\nRUN\n' --frames 300 --screenshot out.png` is run with a valid ROM
- **THEN** the command writes `out.png` with `HI` visible on the Spectrum screen

#### Scenario: Match the typed BASIC reference
- **WHEN** the typed BASIC command is run with the licensed 48K ROM and the documented frame count
- **THEN** the screenshot matches the checked-in reference PNG pixel for pixel

#### Scenario: Reproducible typed run
- **WHEN** the same ROM and `--type`, `--frames`, and `--screenshot` options are run twice
- **THEN** the resulting screenshots are pixel-identical

## MODIFIED Requirements

### Requirement: Typed input
`type_text` SHALL feed text to the keyboard matrix with frame-based timing, automatic shifts and symbols, ENTER from newline, and Spectrum BASIC K-mode keyword entry when typing BASIC source at the prompt.

#### Scenario: BASIC line
- **WHEN** `10 PRINT "HI"` followed by ENTER is typed at the BASIC prompt (with K-mode keyword entry rules)
- **THEN** the program line appears in the listing
