"""
Razer Core X V2 - case temperature listener (READ ONLY)

When the case temperature changes, the enclosure sends this packet by itself
on interface 1 (seen in a capture):
    05 47 <temperature C>      example: 05 47 28  -> 40 C

This script sends no command to the enclosure; it only listens for packets.
It also works while Synapse is open; compare the values with those in Synapse.

Run:
    py listen_temperature.py
To stop: Ctrl+C
"""

import datetime
import time

VID = 0x1532
PID = 0x0F51  # Razer Core X V2


def main():
    import hid

    candidates = [d for d in hid.enumerate(VID, PID) if d.get("interface_number") == 1]
    if not candidates:
        raise SystemExit("Core X V2 (interface 1) not found. Is the enclosure connected and on?")

    h = hid.device()
    h.open_path(candidates[0]["path"])
    h.set_nonblocking(False)
    print("Listening... (stop with Ctrl+C)")
    print("To warm up the enclosure you can run a game or a GPU test.\n")

    last_message = time.time()
    try:
        while True:
            data = h.read(64, 1000)  # wait at most 1 s
            now = datetime.datetime.now().strftime("%H:%M:%S")
            if data:
                raw = bytes(data)
                if len(raw) >= 3 and raw[0] == 0x05 and raw[1] == 0x47:
                    print(f"[{now}] CASE TEMPERATURE: {raw[2]} C   (raw: {raw[:8].hex(' ')})")
                else:
                    print(f"[{now}] Other packet: {raw[:16].hex(' ')}")
                last_message = time.time()
            elif time.time() - last_message > 30:
                print(f"[{now}] ...no new packet for 30 s (the temperature may not have changed)")
                last_message = time.time()
    except KeyboardInterrupt:
        print("\nStopped.")
    finally:
        h.close()


if __name__ == "__main__":
    main()
