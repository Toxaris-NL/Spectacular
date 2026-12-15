# Control API

JSON-RPC 2.0, one JSON object per line ("JSON lines"), over **stdio** (`spectacular serve --stdio`) or **TCP on localhost** (`spectacular serve --listen 127.0.0.1:7878`).
No authentication in v1: bind to loopback only. Binary payloads are base64 strings. Addresses and values are numbers (decimal); strings with `0x` prefix are also accepted.
The GUI uses the same commands internally via the session channel.

Semantics: commands are applied by the session thread between instructions (when paused or stepping) or between frames (while running). Debugger reads/writes
never advance time or fire watchpoints.

## Methods

### Machine control
| Method | Params | Result |
|---|---|---|
| `machine.reset` | `{hard?: bool}` | `{}` |
| `machine.pause` / `machine.resume` | `{}` | `{state}` |
| `machine.run` | `{frames?: n, tstates?: n, until?: StopCond, speed?: "realtime"\|"max"}` | `{reason, frames, tstates, pc}` |
| `machine.step` | `{count?: n}` | `{pc, tstates}` |
| `machine.step_over` / `machine.step_out` | `{}` | `{pc}` |
| `machine.info` | `{}` | `{model, tstate, frame, running, rom, load_mode}` |
| `config.get` / `config.set` | `{key, value?}` | `{value}` |

`StopCond`: `{"pc": 0x1234}` \| `{"mem_write": {"addr": a, "len": n}}` \| `{"key_request": true}` \| `{"tape_end": true}` \| `{"tstate": n}` \| `{"expr": "A==0 && HL>0x8000"}`.

### CPU and memory
| Method | Params | Result |
|---|---|---|
| `cpu.regs` | `{}` | `{af, bc, de, hl, af_, bc_, de_, hl_, ix, iy, sp, pc, i, r, iff1, iff2, im, halted, wz}` |
| `cpu.set_regs` | partial register map | `{}` |
| `mem.peek` | `{addr}` | `{value}` |
| `mem.read` | `{addr, len}` | `{data: base64}` |
| `mem.poke` | `{addr, value}` | `{}` |
| `mem.write` | `{addr, data: base64}` | `{}` |
| `mem.dump` | `{addr, len, path?, format: "bin"\|"hex"\|"z80"\|"sna"\|"scr"}` | `{path? or data}` |
| `disasm` | `{addr, count}` | `{lines: [{addr, bytes, text}]}` |
| `trace.get` | `{count?}` | `{entries}` (the instruction trace ring) |

### Breakpoints
`break.add` `{kind: "pc"\|"read"\|"write"\|"port_in"\|"port_out"\|"tstate", addr?, len?, cond?}` -> `{id}`; `break.remove` `{id}`; `break.list`; `break.clear`.

### Input
| Method | Params | Result |
|---|---|---|
| `input.type` | `{text, hold_frames?, gap_frames?, wait?: bool}` | `{queued}` (with `wait`: returns when the queue is drained) |
| `input.key` | `{key: "A"\|"ENTER"\|"CAPS_SHIFT"\|..., down: bool}` | `{}` |
| `input.joystick` | `{kind: "kempston"\|"sinclair1"\|"sinclair2"\|"cursor", state: {left,right,up,down,fire}}` | `{}` |
| `input.wait_key_request` | `{timeout_frames?}` | `{waited_frames}` (returns when the program is waiting for a key) |

### Tape
`tape.load` `{path or data}`, `tape.play`, `tape.stop`, `tape.rewind`, `tape.mode` `{mode: "realtime"|"accelerated"|"instant"}`,
`tape.info` -> `{blocks: [...], position, playing}`, `tape.save_start` / `tape.save_stop` -> `{tap: base64 or path}`.

### State and files
`snapshot.load` `{path or data}` (SNA/Z80), `snapshot.save` `{path, format}`, `state.save` -> `{id}` (in-memory snapshot, fast), `state.restore` `{id}`, `state.drop` `{id}`.

### Output
| Method | Params | Result |
|---|---|---|
| `screen.get` | `{format: "png"\|"jpg"\|"gif"\|"scr"\|"rgba", border?: bool, scale?: n}` | `{data: base64}` or `{path}` |
| `screen.text` | `{mode?: "grid"\|"ocr", font?: path}` | `{lines: [..], confidence?}` |
| `screen.record` | `{path, format: "gif", every?: n, frames?: n}` / `screen.record_stop` | `{}` |
| `output.capture` | `{enable: bool}` and `output.read` `{clear?: bool}` | `{text}`: characters printed via `RST 0x10` since the last read |

## Notifications (server to client)

`event.break` `{id, pc}`; `event.key_request` `{pc}`; `event.tape` `{state, block}`; `event.frame` `{n}` (only if subscribed); `event.output` `{text}` (if subscribed).
`events.subscribe` `{events: [..]}`.

## Errors

JSON-RPC errors with codes: -32602 invalid params, 1001 ROM missing, 1002 unsupported format, 1003 parse error (includes `what`), 1004 timeout, 1005 not paused.

## Example session

```json
{"jsonrpc":"2.0","id":1,"method":"machine.run","params":{"frames":150,"speed":"max"}}
{"jsonrpc":"2.0","id":2,"method":"input.type","params":{"text":"PRINT 6*7\n","wait":true}}
{"jsonrpc":"2.0","id":3,"method":"machine.run","params":{"frames":20,"speed":"max"}}
{"jsonrpc":"2.0","id":4,"method":"screen.text","params":{}}
```
