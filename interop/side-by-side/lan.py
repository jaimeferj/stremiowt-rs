"""A stand-in for the network at home: a proxy that takes every address to this same computer.

The original refuses an invite to 127.0.0.1, and in the sandbox there is no other address.
"""

import re
import socket
import socketserver
import threading


def copy(source, target):
    try:
        while data := source.recv(65536):
            target.sendall(data)
        target.shutdown(socket.SHUT_WR)
    except OSError:
        pass


class Request(socketserver.BaseRequestHandler):
    def handle(self):
        head = b""
        while b"\r\n\r\n" not in head:
            if not (data := self.request.recv(65536)):
                return
            head += data
        # The relay closes after every answer, so there is one request here.
        method, port, rest = re.fullmatch(rb"(\w+) http://192\.168\.7\.1:(\d+)(/.*)", head, re.DOTALL).groups()
        with socket.create_connection(("127.0.0.1", int(port))) as relay:
            relay.sendall(method + b" " + rest)
            threading.Thread(target=copy, args=(self.request, relay), daemon=True).start()
            copy(relay, self.request)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


Server(("127.0.0.1", 3128), Request).serve_forever()
