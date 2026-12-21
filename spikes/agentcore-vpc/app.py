# M1.0 spike (throwaway): AgentCore Runtime in VPC mode. On each invocation the
# container probes what it can reach: direct internet, instance metadata, the
# egress proxy, and allowed and refused destinations through the proxy.
import json
import os
import socket
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

PROXY_HOST = os.environ.get("PROXY_HOST", "")
PROXY_PORT = int(os.environ.get("PROXY_PORT", "3128"))
STARTED = time.time()


def tcp(host, port, timeout=3.0):
    t0 = time.time()
    try:
        with socket.create_connection((host, port), timeout=timeout):
            return {"ok": True, "ms": round((time.time() - t0) * 1000)}
    except OSError as e:
        return {"ok": False, "error": type(e).__name__, "ms": round((time.time() - t0) * 1000)}


def connect_via_proxy(target, timeout=5.0):
    # HTTPS CONNECT through the proxy; returns the proxy's status line.
    try:
        with socket.create_connection((PROXY_HOST, PROXY_PORT), timeout=timeout) as s:
            s.sendall(f"CONNECT {target}:443 HTTP/1.1\r\nHost: {target}:443\r\n\r\n".encode())
            line = s.recv(256).split(b"\r\n", 1)[0].decode(errors="replace")
            return {"status": line}
    except OSError as e:
        return {"error": type(e).__name__}


def probe():
    return {
        "uptime_s": round(time.time() - STARTED, 1),
        "dns_pypi": _resolve("pypi.org"),
        "direct_internet_1.1.1.1:443": tcp("1.1.1.1", 443),
        "direct_pypi.org:443": tcp("pypi.org", 443),
        "metadata_169.254.169.254:80": tcp("169.254.169.254", 80, 2.0),
        "proxy_ssh_port_22": tcp(PROXY_HOST, 22, 2.0),
        "proxy_port": tcp(PROXY_HOST, PROXY_PORT),
        "via_proxy_pypi.org": connect_via_proxy("pypi.org"),
        "via_proxy_github.com": connect_via_proxy("github.com"),
        "via_proxy_example.com": connect_via_proxy("example.com"),
        "via_proxy_private_10.99.0.10": connect_via_proxy("10.99.0.10"),
        "via_proxy_metadata": connect_via_proxy("169.254.169.254"),
    }


def _resolve(name):
    try:
        return sorted({a[4][0] for a in socket.getaddrinfo(name, 443)})[:2]
    except OSError as e:
        return type(e).__name__


class Handler(BaseHTTPRequestHandler):
    def _send(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/ping":
            self._send(200, {"status": "Healthy", "time_of_last_update": int(time.time())})
        else:
            self._send(404, {})

    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        self._send(200, probe())

    def log_message(self, *args):
        pass


HTTPServer(("0.0.0.0", 8080), Handler).serve_forever()
