"""
Decodes the Razer (Core X V2) traffic in a .pcapng file captured with USBPcap.
Does not need Wireshark/tshark.

Usage:
    py tools\\decode_pcap.py captures\\3_case_temperature_41_40.pcapng
    py tools\\decode_pcap.py file.pcapng --all     (also shows the repeated 0x0D/0x81 reads)

Output: for every USB device (bus.address) the 90-byte Razer feature reports
(SET = from the computer to the device, REPLY = from the device) and interrupt packets.
"""

import struct
import sys
from collections import Counter


def packets(path):
    with open(path, "rb") as f:
        d = f.read()
    i, interfaces = 0, []
    while i + 8 <= len(d):
        kind, length = struct.unpack_from("<II", d, i)
        body = d[i + 8:i + length - 4]
        if kind == 1:  # Interface Description Block
            interfaces.append(struct.unpack_from("<H", body, 0)[0])
        elif kind == 6:  # Enhanced Packet Block
            iid, high, low, captured, _ = struct.unpack_from("<IIIII", body, 0)
            if interfaces[iid] == 249:  # LINKTYPE_USBPCAP
                yield ((high << 32) | low) / 1e6, body[20:20 + captured]
        i += length


def decode(path, show_all=False):
    t0 = None
    counter = Counter()
    for ts, p in packets(path):
        t0 = ts if t0 is None else t0
        hl, _irp, _st, _fn, info, bus, address, ep, transfer, _dl = struct.unpack_from("<HQIHBHHBBI", p, 0)
        data = p[hl:]
        device = f"{bus}.{address}"
        from_device = info & 1
        when = f"{ts - t0:7.2f}s"
        if transfer == 1 and from_device and data:  # interrupt IN (mouse movement etc. with --all)
            if data[:2] != b"\x05\x47" and not show_all:
                continue
            print(f"{when} {device} INT ep=0x{ep:02x}  {data[:16].hex(' ')}"
                  + (f"   <- case temperature {data[2]} C" if data[:2] == b"\x05\x47" else ""))
            continue
        if transfer != 2:
            continue
        stage = p[27] if hl >= 28 else None
        if stage == 0 and not from_device and len(data) >= 8 + 90 and data[0] == 0x21 and data[1] == 0x09:
            r = data[8:98]
            label = "SET  "
        elif from_device and len(data) >= 90 and data[-90:][6] in (0x0D, 0x0F, 0x00, 0x02, 0x03, 0x05, 0x07):
            r = data[-90:]
            label = "REPLY"
        else:
            continue
        key = (device, label, r[6], r[7])
        counter[key] += 1
        if not show_all and (r[6], r[7]) == (0x0D, 0x81) and counter[key] > 2:
            continue
        print(f"{when} {device} {label} status=0x{r[0]:02x} tid=0x{r[1]:02x} class=0x{r[6]:02x} "
              f"command=0x{r[7]:02x} size={r[5]} args={r[8:8 + min(16, max(r[5], 4))].hex(' ')}" + (" ..." if r[5] > 16 else ""))
    print("\nSummary (device, type, class, command): count")
    for k, v in sorted(counter.items()):
        print(f"  {k[0]} {k[1]} 0x{k[2]:02x}/0x{k[3]:02x}: {v}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
    else:
        decode(sys.argv[1], "--all" in sys.argv)
