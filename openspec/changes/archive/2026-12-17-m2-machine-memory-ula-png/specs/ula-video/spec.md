# Spec Delta

## MODIFIED Requirements

### Requirement: Screen composition
The framebuffer SHALL show the 256x192 bitmap with attributes (ink, paper, bright, flash) inside the border area.

#### Scenario: Boot screen
- **WHEN** the 48K ROM has booted
- **THEN** the copyright text `(c) 1982 Sinclair Research Ltd` is visible and the screenshot equals the stored reference PNG pixel for pixel

### Requirement: Border
Writes to any port with bit 0 reset SHALL update border colour from bits 0-2, MIC output from bit 3, and speaker output from bit 4. Speaker transitions SHALL be recorded with their frame T-state. The visible border size SHALL be configurable (default 48 left/right, 48 top, 56 bottom).

#### Scenario: Border stripe
- **WHEN** the CPU changes the border colour mid-frame
- **THEN** the change appears at the corresponding framebuffer line and approximate column

#### Scenario: MIC and speaker outputs
- **WHEN** the CPU writes values with different bits 3 and 4 to port 0xFE
- **THEN** the MIC and speaker output levels follow those bits and speaker transitions are timestamped

### Requirement: Headless rendering
The headless CLI SHALL render the 48K framebuffer without a window and write it as a PNG after the requested number of frames.

#### Scenario: CLI screenshot
- **WHEN** `spectacular run --rom <file> --frames 200 --screenshot out.png` runs with a valid 48K ROM
- **THEN** a PNG of the framebuffer is written
