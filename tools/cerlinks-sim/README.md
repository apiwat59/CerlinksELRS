# CerLinks ELRS Simulator

A Windows desktop app (Rust + egui) for running a CerlinksELRS TX module without a handset.

- **Handset / Remote**: connect to the module over USB, see whether it runs TX or RX firmware, and turn on **Auto Start**, so the TX starts its radio at power-on with safe channel values. Needs CerlinksELRS v0.10.0 or later on the module.
- **Virtual joystick (USB serial)**: send CRSF `RC_CHANNELS` frames (0x16) to the TX at 50–500 Hz from the mouse, keyboard (W/S throttle, A/D yaw, arrows pitch/roll) or a USB gamepad, plus CH5 ARM (only with throttle low), a 3-position CH6 and CH7/CH8. Connected to a receiver, it shows the channels the receiver outputs instead.

Switching between TX and RX means flashing the other firmware from the same private pair (`tools/build_pair.py`); the app does not flash.

Fit an antenna before the module transmits. Auto Start makes the TX transmit as soon as it is powered.

## Build

```
cargo build --release
```

`cerlinks-sim --probe COM5 460800` pings a board and lists its CRSF parameters without sending stick data. Settings are kept in `%APPDATA%\CerLinks\elrs-sim.json`. The Kanit fonts are patched with pre-stacked Thai marks (same as CerLinks VTX Switch) because egui does not shape text.
