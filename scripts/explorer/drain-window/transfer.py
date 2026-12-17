"""Move one study archive through the VM's private NAT interface only."""
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import ipaddress
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import threading

S = "/Applications/Sheprd.app/Contents/MacOS/sheprd"


def transfer(guest, path, receive):
    if not guest.startswith("/tmp/mfdrain.") or not guest[13:].isalnum():
        raise ValueError("use a dedicated mktemp guest directory")
    command = [S, "machine", "exec", "moonframe-cast", "--timeout", "100", "--cwd", guest, "--"]
    network = subprocess.check_output(command + ["/bin/bash", "-ec",
        """[[ $(sysctl -n hw.model) == VirtualMac* ]]
        ipconfig getifaddr en0
        route -n get default | awk '/gateway:/ { print $2 }'"""], text=True)
    origin, gateway = network.strip().splitlines()
    if not all(ipaddress.ip_address(a).is_private for a in (origin, gateway)):
        raise ValueError("private VM network required")
    token = "/" + secrets.token_hex(16)

    class Transfer(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def allowed(self):
            return self.client_address[0] == origin and self.path == token

        def do_GET(self):
            if not self.allowed() or receive:
                return self.send_error(404)
            self.send_response(200)
            self.send_header("Content-Length", str(path.stat().st_size))
            self.end_headers()
            with path.open("rb") as f:
                shutil.copyfileobj(f, self.wfile)

        def do_PUT(self):
            size = int(self.headers.get("Content-Length", "0"))
            if not self.allowed() or not receive or not 0 < size <= 16_000_000:
                return self.send_error(404)
            with path.open("xb") as f:
                f.write(self.rfile.read(size))
            self.send_response(200)
            self.end_headers()

    with HTTPServer((gateway, 0), Transfer) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            curl = ["curl", "--noproxy", "*", "-fsS", "--max-time", "80"]
            curl += ["-T", path.name] if receive else ["-o", path.name]
            subprocess.run(command + curl + [f"http://{gateway}:{server.server_port}{token}"], check=True)
        finally:
            server.shutdown()
    local = hashlib.sha256(path.read_bytes()).hexdigest()
    remote = subprocess.check_output(command + ["shasum", "-a", "256", path.name], text=True)
    if remote.split()[0] != local:
        raise ValueError("transfer mismatch")
    print(path.name, local)


if __name__ == "__main__":
    transfer(sys.argv[1], Path(sys.argv[2]), sys.argv[3:] == ["receive"])

