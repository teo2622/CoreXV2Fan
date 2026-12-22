"""
Sahte LibreHardwareMonitor web sunucusu (http://localhost:8085/data.json).
GPU Hot Spot: 0-8 sn 55 C, 8-18 sn 90'a tirmanir, 22 sn'ye kadar 90, sonra 60. Guc 41 W.
Kullanim:  py test\\sahte_lhm.py   (ayri bir pencerede acik birak)
"""
import http.server
import json
import time

T0 = time.time()


def gpu():
    t = time.time() - T0
    if t < 8:
        return 55.0
    if t < 18:
        return 55 + (t - 8) * 3.5
    return 90.0 if t < 22 else 60.0


class Isleyici(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        g = gpu()
        d = {"Text": "Sensor", "Value": "", "Children": [{"Text": "PC", "Value": "", "Children": [
            {"Text": "AMD Radeon RX 9070 XT", "Value": "", "Children": [
                {"Text": "Temperatures", "Value": "", "Children": [
                    {"Text": "GPU Core", "Value": f"{g - 12:.1f} °C".replace(".", ","), "Children": [], "Type": "Temperature"},
                    {"Text": "GPU Hot Spot", "Value": f"{g:.1f} °C", "Children": [], "SensorId": "/gpu-amd/0/temperature/1", "Type": "Temperature"}]},
                {"Text": "Powers", "Value": "", "Children": [
                    {"Text": "GPU Package", "Value": "41.0 W", "Children": [], "Type": "Power"}]}]}]}]}
        govde = json.dumps(d).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(govde)

    def log_message(self, *a):
        pass


if __name__ == "__main__":
    print("Sahte LHM: http://localhost:8085/data.json (Ctrl+C ile kapat)")
    http.server.HTTPServer(("127.0.0.1", 8085), Isleyici).serve_forever()
