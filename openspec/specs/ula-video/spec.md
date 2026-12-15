# ula-video Specification

## Purpose
Render the Spectrum display (bitmap, attributes, border, flash) deterministically from machine state and frame timing.

## Requirements

### Requirement: Screen composition
The framebuffer SHALL show the 256x192 bitmap with attributes (ink, paper, bright, flash) inside the border area.

#### Scenario: Boot screen
- **WHEN** the 48K ROM has booted
- **THEN** the screenshot equals the stored reference PNG pixel for pixel

### Requirement: Border
The border colour SHALL follow writes to port 0xFE bits 0-2, with the visible size configurable (default 48 left/right, 48 top, 56 bottom).

#### Scenario: Border stripe
- **WHEN** the CPU changes the border colour mid-frame
- **THEN** the change appears at the corresponding framebuffer line and approximate column

### Requirement: Flash
Flash attributes SHALL swap ink and paper every 16 frames.

#### Scenario: Flash phase
- **WHEN** 16 frames elapse
- **THEN** pixels of flashing attribute cells swap ink/paper

### Requirement: Palette
The palette SHALL be configurable with defaults of normal intensity about 0xD7 and bright 0xFF.

#### Scenario: Black
- **WHEN** ink is black with bright set
- **THEN** the pixel is (0,0,0)

### Requirement: Headless rendering
Rendering SHALL be available without any window.

#### Scenario: CLI screenshot
- **WHEN** `spectacular run --frames 200 --screenshot out.png` runs
- **THEN** a PNG of the framebuffer is written
