# Spec Delta

## MODIFIED Requirements

### Requirement: Contention hook
Every CPU memory and port access SHALL call the bus contention hook before the access, and the hook SHALL default to no delay until contention is enabled. Internal CPU cycles SHALL be accounted for through bus ticks in the order required by the instruction's bus-cycle sequence.

#### Scenario: Contention enabled
- **WHEN** contention is enabled and the CPU reads address 0x4000 at frame T-state 14335
- **THEN** the access is delayed by 6 T-states

#### Scenario: CPU access and internal-cycle ordering
- **WHEN** an instruction performs memory or port accesses and internal cycles
- **THEN** each access is preceded by its contention-hook call, internal cycles are represented by ticks, and the ordered bus activity and T-state count match the SingleStepTests cycle list
