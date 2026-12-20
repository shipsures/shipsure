# Spike S2 (throwaway): the smallest AgentCore Runtime container. Answers
# GET /ping and POST /invocations on port 8080, and reports how long this
# process has been running, so cold and warm starts can be told apart.
import json
import os
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

STARTED = time.time()
CALLS = {"n": 0}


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
        length = int(self.headers.get("content-length", 0))
        self.rfile.read(length)
        CALLS["n"] += 1
        self._send(200, {"uptime_s": round(time.time() - STARTED, 3), "calls": CALLS["n"], "pid": os.getpid()})

    def log_message(self, *args):
        pass


HTTPServer(("0.0.0.0", 8080), Handler).serve_forever()
