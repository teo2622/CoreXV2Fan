"""
Razer Core X V2 - device finder (READ ONLY)

This script sends no command to the device; it only lists the Razer
(VID 0x1532) devices that Windows sees and writes the result to a file.

Setup (once):
    pip install hidapi

Run:
    python find_device.py

The output is printed and also saved as "corex_report.txt" in the current folder.
"""

import datetime
import platform
import subprocess
import sys

RAZER_VID = 0x1532
REPORT = "corex_report.txt"

lines = []


def write(text=""):
    print(text)
    lines.append(text)


def hid_devices():
    write("=" * 60)
    write("1) HID devices (VID 0x1532)")
    write("=" * 60)
    try:
        import hid
    except ImportError:
        write("! The 'hid' module is missing. Run this first:  pip install hidapi")
        return

    try:
        devices = hid.enumerate(RAZER_VID, 0)
    except Exception as e:
        write(f"! Could not list HID devices: {e}")
        return

    if not devices:
        write("No Razer HID device found.")
        return

    for i, d in enumerate(devices, 1):
        write(f"--- #{i} ---")
        write(f"  Product       : {d.get('product_string')}")
        write(f"  Manufacturer  : {d.get('manufacturer_string')}")
        write(f"  PID           : 0x{d.get('product_id', 0):04x}")
        write(f"  Interface     : {d.get('interface_number')}")
        write(f"  Usage page    : 0x{d.get('usage_page', 0):04x}")
        write(f"  Usage         : 0x{d.get('usage', 0):04x}")
        write(f"  Release       : 0x{d.get('release_number', 0):04x}")
        path = d.get("path")
        if isinstance(path, bytes):
            path = path.decode(errors="replace")
        write(f"  Path          : {path}")
    write()


def pnp_devices():
    write("=" * 60)
    write("2) All Razer devices Windows sees (including non-HID ones)")
    write("=" * 60)
    if platform.system() != "Windows":
        write("This section only works on Windows; skipped.")
        return

    command = (
        "Get-PnpDevice -PresentOnly | "
        "Where-Object { $_.InstanceId -match 'VID_1532' } | "
        "Select-Object Status, Class, FriendlyName, InstanceId | "
        "Format-List"
    )
    try:
        result = subprocess.run(
            ["powershell", "-NoProfile", "-Command", command],
            capture_output=True,
            text=True,
            timeout=30,
        )
        output = result.stdout.strip()
        write(output if output else "No Razer device in the PnP list.")
        if result.stderr.strip():
            write(f"(PowerShell warning: {result.stderr.strip()})")
    except Exception as e:
        write(f"! Could not run PowerShell: {e}")
    write()


def main():
    write(f"Razer Core X V2 device report - {datetime.datetime.now():%Y-%m-%d %H:%M}")
    write(f"Python {sys.version.split()[0]} / {platform.platform()}")
    write()
    hid_devices()
    pnp_devices()

    with open(REPORT, "w", encoding="utf-8") as f:
        f.write("\n".join(lines))
    print(f"\nReport saved: {REPORT}")


if __name__ == "__main__":
    main()
