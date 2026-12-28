"""A stand-in for Stremio's page in the original's tests: the debugging port, one page, and an answer to every call.

Nothing plays in it. It prints what it is asked, except for what the original asks all the time.
"""

import base64
import hashlib
import json
import re
import socketserver
import struct

PORT = 9333
PAGES = [
    {
        "type": "page",
        "title": "Stremio",
        "url": "https://web.stremio.com/#/",
        "webSocketDebuggerUrl": f"ws://127.0.0.1:{PORT}/devtools/page/1",
    }
]


class Page(socketserver.StreamRequestHandler):
    version = None

    def handle(self):
        lines = iter(lambda: self.rfile.readline().decode().rstrip("\r\n"), "")
        next(lines, None)
        headers = {k.lower(): v.strip() for k, _, v in (line.partition(":") for line in lines)}
        if headers.get("upgrade", "").lower() == "websocket":
            self.upgrade(headers["sec-websocket-key"])
            while (call := self.read()) is not None:
                self.answer(json.loads(call))
        else:
            body = json.dumps(PAGES).encode()
            head = f"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {len(body)}\r\n\r\n"
            self.wfile.write(head.encode() + body)

    def upgrade(self, key):
        digest = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        accept = base64.b64encode(digest).decode()
        head = f"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        self.wfile.write(head.encode())

    def read(self):
        """The next message, or None when they leave."""
        message = b""
        while True:
            head = self.rfile.read(2)
            if len(head) < 2 or head[0] & 15 == 8:
                return None
            size = head[1] & 127
            if size == 126:
                size = struct.unpack(">H", self.rfile.read(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.rfile.read(8))[0]
            mask = self.rfile.read(4)
            data = bytes(byte ^ mask[i & 3] for i, byte in enumerate(self.rfile.read(size)))
            if head[0] & 8:  # .NET says now and then that it is still there
                continue
            message += data
            if head[0] & 128:
                return message

    def answer(self, call):
        code = call.get("params", {}).get("expression", "")
        value = None
        if found := re.search(r"VERSION = '([^']+)'", code):
            Page.version = found[1]
            print("page: has the original's script,", Page.version, flush=True)
        elif code.endswith("window.__wt.version"):
            value = Page.version
        elif "needsReload" in code:
            value = False
        elif call["method"] != "Emulation.setDefaultBackgroundColorOverride" and not code.endswith("window.__wt.state()"):
            print("page:", call["method"], code[:100], flush=True)
        body = json.dumps({"id": call["id"], "result": {"result": {"type": "object", "value": value}}}).encode()
        size = bytes([len(body)]) if len(body) < 126 else b"\x7e" + struct.pack(">H", len(body))
        self.wfile.write(b"\x81" + size + body)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


Server(("127.0.0.1", PORT), Page).serve_forever()
