# audio-beeper Specification

## Purpose
Reproduce the 1-bit beeper (and tape EAR/MIC sounds) from timestamped toggle events, independent of the host sample rate.

## Requirements

### Requirement: Event log
The core SHALL record each change of the speaker bit (port 0xFE bit 4) with its frame T-state.

#### Scenario: Toggle log
- **WHEN** the program toggles the speaker twice in one frame
- **THEN** two events with increasing T-states are available after the frame

### Requirement: Resampling
The frontend SHALL convert events to host-rate samples with band-limited synthesis (no naive sampling aliasing).

#### Scenario: Tone
- **WHEN** a 1 kHz beep plays
- **THEN** the output is a clean tone without audible aliasing

### Requirement: Pacing
Real-time pacing SHALL follow the audio buffer fill (or vsync as fallback) without underruns at normal load.

#### Scenario: No underruns
- **WHEN** running for 60 seconds under normal load
- **THEN** no buffer underruns are reported

### Requirement: Mute and uncapped mode
Audio SHALL be muted when the session runs uncapped (headless, accelerated tape loading).

#### Scenario: Accelerated load
- **WHEN** a tape is loading in accelerated mode
- **THEN** no audio is output until the tape stops
