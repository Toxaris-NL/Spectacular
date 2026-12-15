# joystick Specification

## Purpose
Kempston, Sinclair 1/2 and Cursor joysticks, fed from keyboard and gamepads.

## Requirements

### Requirement: Kempston
Kempston SHALL be read from port 0x1F with active-high bits (0 right, 1 left, 2 down, 3 up, 4 fire) and configurable partial decoding (default `(port & 0xE0) == 0`).

#### Scenario: Fire and right
- **WHEN** fire and right are held and the CPU reads port 0x001F
- **THEN** the value is 0x11

### Requirement: Sinclair and Cursor
Sinclair 1 (6/7/8/9/0 = left/right/down/up/fire), Sinclair 2 (1/2/3/4/5), and Cursor (5/8/6/7 = left/right/down/up, 0 = fire) SHALL work by injecting key presses into the keyboard matrix.

#### Scenario: Sinclair 1 up
- **WHEN** Sinclair 1 up is pressed
- **THEN** key 9 is down in the matrix

### Requirement: Gamepad and keyboard sources
Joystick input SHALL be accepted from gamepads (`gilrs`), host keyboard bindings, and the control API.

#### Scenario: Gamepad
- **WHEN** a connected gamepad D-pad is pushed left
- **THEN** the configured joystick type sees left

### Requirement: Configurable wiring
The user SHALL choose which joystick types are active; inactive types SHALL have no effect.

#### Scenario: Kempston disabled
- **WHEN** Kempston is disabled and the CPU reads port 0x1F
- **THEN** the value is the unclaimed-port value
