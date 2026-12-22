"""
Razer Core X V2 - fan speed test tool

The command captured from Synapse:
    class 0x0D, command 0x01, arguments: 00 06 <RPM high byte> <RPM low byte>
    (to read: same class, command 0x81)

Usage (first close Synapse completely from the system tray):
    py fan_speed.py read           -> reads the fan's current state (changes nothing)
    py fan_speed.py set 800        -> sets the fan to 800 rpm, then reads for 10 s
    py fan_speed.py set 1000       -> back to Synapse's lowest value

Safety: values outside 300-1800 rpm are refused.
When you open Synapse again it applies its own setting.
"""

import sys
import time

VID = 0x1532
PID = 0x0F51  # Razer Core X V2
MIN_RPM = 300
MAX_RPM = 1800

STATUS = {
    0x00: "new",
    0x01: "busy",
    0x02: "SUCCESS",
    0x03: "FAILED",
    0x04: "timeout",
    0x05: "NOT SUPPORTED",
}


def build_report(cls, command, arguments, tid=0x00):
    """Builds Razer's 90-byte feature report."""
    r = bytearray(90)
    r[0] = 0x00          # status (always 0 in a request)
    r[1] = tid           # transaction id
    r[2] = 0x00          # remaining packets (2 bytes)
    r[3] = 0x00
    r[4] = 0x00          # protocol
    r[5] = 6             # data size (Synapse always sends 6)
    r[6] = cls
    r[7] = command
    for i, b in enumerate(arguments):
        r[8 + i] = b
    crc = 0
    for b in r[2:88]:
        crc ^= b
    r[88] = crc
    r[89] = 0x00
    return bytes(r)


def open_device():
    import hid

    candidates = [d for d in hid.enumerate(VID, PID) if d.get("interface_number") == 0]
    if not candidates:
        sys.exit("Core X V2 (interface 0) not found. Is the enclosure connected and on?")
    h = hid.device()
    h.open_path(candidates[0]["path"])
    return h


def send_and_read(h, report):
    h.send_feature_report(b"\x00" + report)  # report id 0 first
    for _ in range(20):
        time.sleep(0.05)
        reply = bytes(h.get_feature_report(0, 91))
        if len(reply) == 91:
            reply = reply[1:]  # drop the report id
        status = reply[0]
        if status != 0x01:  # the reply is ready unless busy
            return reply
    return reply


def print_reply(reply):
    status = reply[0]
    print(f"  Status    : 0x{status:02x} ({STATUS.get(status, '?')})")
    print(f"  Command   : class 0x{reply[6]:02x}, id 0x{reply[7]:02x}")
    print(f"  Arguments : {reply[8:16].hex(' ')}")
    rpm = (reply[10] << 8) | reply[11]
    print(f"  Bytes 2-3 as a number: {rpm}")


def read(h):
    return send_and_read(h, build_report(0x0D, 0x81, [0x00, 0x06]))


def set_speed(h, rpm):
    return send_and_read(h, build_report(0x0D, 0x01, [0x00, 0x06, rpm >> 8, rpm & 0xFF]))


def main():
    if len(sys.argv) < 2 or sys.argv[1] not in ("read", "set"):
        print(__doc__)
        return

    h = open_device()
    try:
        if sys.argv[1] == "read":
            print("Reply:")
            print_reply(read(h))
            return

        if len(sys.argv) < 3 or not sys.argv[2].isdigit():
            sys.exit("Example: py fan_speed.py set 800")
        rpm = int(sys.argv[2])
        if not MIN_RPM <= rpm <= MAX_RPM:
            sys.exit(f"For safety, enter a value between {MIN_RPM} and {MAX_RPM} rpm.")

        print(f"Sending {rpm} rpm...")
        print_reply(set_speed(h, rpm))

        print("\nReading for 10 seconds:")
        for i in range(10):
            time.sleep(1)
            c = read(h)
            print(f"  {i + 1:2d} s: arguments {c[8:16].hex(' ')}  -> {(c[10] << 8) | c[11]}")
    finally:
        h.close()


if __name__ == "__main__":
    main()
