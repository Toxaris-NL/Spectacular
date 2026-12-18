# Spec Delta

## MODIFIED Requirements

### Requirement: Frame length
A 48K frame SHALL be 69,888 T-states (312 lines x 224).

#### Scenario: Frame boundary
- **WHEN** `run_frame` completes
- **THEN** the frame T-state counter has wrapped and the ULA frame interrupt was asserted at T-state 0 of the new frame for 32 T-states, as verified against Fuse

#### Scenario: Instruction-boundary overshoot
- **WHEN** a frame boundary occurs before the current CPU instruction completes
- **THEN** `run_frame` completes that instruction and returns with no more than that instruction's T-state duration beyond the boundary, while successive calls remain aligned to scheduled frame boundaries
