# Core X V2 USB protocol

These notes come from recording Synapse's USB traffic and from tests on a real
enclosure. This is not an official document. "Capture" means the files in the
`captures/` folder.

> **Caution:** Send the enclosure only the commands listed here. Do not probe unknown
> classes and commands by trial and error; it may damage the enclosure. Do not stop
> the fan. If you are looking for a new command, capture Synapse's traffic first.

## Interfaces

USB HID, VID `0x1532`, PID `0x0F51`:

- **MI_00** (usage page 0x0001, usage 0x0006): commands, as feature reports. Windows
  sees it as a keyboard, but it can be opened with hidapi.
- **MI_01** (usage page 0x0001, usage 0x0000): events the enclosure sends on its own
  (interrupt IN, endpoint 0x82).

## Frame

90-byte feature report, report ID 0 (SET_REPORT `21 09 00 03 00 00 5a 00`).
The reply is read with GET_REPORT.

| Byte | Meaning |
|---|---|
| 0 | status: 0x00 request, 0x01 busy, 0x02 success, 0x03 failed, 0x04 timeout, 0x05 not supported |
| 1 | transaction ID (Synapse cycles through 0x00–0x1E) |
| 2–3 | remaining packets |
| 4 | protocol |
| 5 | data size |
| 6 | class |
| 7 | command |
| 8–87 | arguments |
| 88 | CRC: XOR of bytes 2–87 |
| 89 | 0 |

## Commands

| Purpose | Class/command | Size | Arguments | Reply |
|---|---|---|---|---|
| Read device mode | 0x00/0x84 | 2 | – | `<mode>` |
| Take control | 0x00/0x04 | 2 | `03 00` | |
| Set fan speed | 0x0D/0x01 | 6 | `00 06 <rpm high> <rpm low>` | |
| Read fan speed | 0x0D/0x81 | 6 | `00 06` | bytes 3 and 4 are the rpm |
| Set fan mode | 0x0D/0x02 | 6 | `00 06 <mode>`, 00 = Auto, 01 = Manual | |
| Read fan mode | 0x0D/0x82 | 4 | `00 06 00 00` | `00 06 <mode>` |
| Read case temperature | 0x0D/0x85 | 80 | all 00 | `01 <°C>` |
| Logo brightness | 0x03/0x03 | 3 | `00 04 <00–FF>` | |
| Logo effect | 0x03/0x02 | 3 | `00 04 <effect>`, 00 = static, 01 = breathing | |
| Turn the logo on | 0x03/0x00 | 3 | `00 04 01` | |

### Device mode

While the enclosure is in mode 0x00, it rejects every write with 0x03 (failed); reads
work. Synapse sends `03 00` on every start, before the fan and light commands. **Sleep
puts the mode back to 0x00**, so the command has to be sent again after waking up.

### Fan

- The value you send is the target speed; the enclosure's own firmware regulates the
  fan. The 1000 rpm lower limit exists only in Synapse.
- In Auto the enclosure changes the target itself, based on temperature. 0x0D/0x01 is
  applied even in Auto. In Manual the enclosure does not change the target.
- The fan moves to its target slowly: it waits about 4 s, then changes by 15–20 rpm
  per second.
- During a change 0x0D/0x81 returns values in steps of 60 rpm, and the exact target
  once it gets close. Whether this is a real measurement is not certain.

### Case temperature event

When the temperature changes, the enclosure sends `05 47 <°C>` on MI_01
(`05 47 28` = 40 °C).

### Logo light

The first two argument bytes are `00 04` (04 = logo). On every effect change Synapse
sends the "effect" and "turn on" commands twice. No color command was seen. Turning
the light off with the display is done by software, not by the enclosure.

## Captures

The USBPcap captures in the `captures/` folder contain only the Core X V2's packets.
Packets of other devices connected at the time and information about the PC were
removed.

| File | Contents |
|---|---|
| `1_fan_speed_change.pcapng` | changing the fan speed in Synapse |
| `2_synapse_idle.pcapng` | Synapse idle |
| `3_case_temperature_41_40.pcapng` | case temperature event, 41 → 40 °C |
| `4_logo_light.pcapng` | logo brightness and effect |
| `5_synapse_auto.pcapng` | fan mode, Auto and Manual |
| `6_synapse_startup.pcapng` | Synapse starting after sleep, device mode |

To decode one: `py tools\decode_pcap.py captures\5_synapse_auto.pcapng` (the output is
in Turkish). In Wireshark, filter the requests with `usb.bmRequestType == 0x21`.

Before you share a new capture, remove the packets of other devices: mouse, keyboard
and Bluetooth traffic may contain personal data.
