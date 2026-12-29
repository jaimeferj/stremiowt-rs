"""Two copies of the packaged helper, a test tone each and a relay on this machine. No Stremio or microphone."""

import json
import subprocess
import sys
import threading
import time
from contextlib import ExitStack
from queue import Queue


def start(stack, part):
    child = stack.enter_context(subprocess.Popen(
        [sys.argv[1], part], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8"
    ))
    stack.callback(child.kill)
    lines = Queue()

    def read():
        for line in child.stdout:
            lines.put(json.loads(line))
        lines.put(None)

    threading.Thread(target=read, daemon=True).start()

    def send(**fields):
        print(json.dumps(fields), file=child.stdin, flush=True)

    def wait(kind, **fields):
        end = time.monotonic() + 30
        while True:
            msg = lines.get(timeout=max(0, end - time.monotonic()))
            if msg is None or msg["is"] == "error":
                raise RuntimeError(f"{part} stopped: {msg}")
            if msg["is"] == kind and fields.items() <= msg.items():
                return msg

    return send, wait, child


with ExitStack() as stack:
    relay, ready, server = start(stack, "relay")
    relay(token="test")
    port = ready("relay")["port"]
    people = [start(stack, "call") for _ in range(2)]
    ids = []
    for send, wait, _ in people:
        send(do="join", direct=False, sound="test:tone", relay={"url": f"http://127.0.0.1:{port}", "token": "test"})
        ids.append(wait("ready")["id"])
    relay(do="people", list=ids)
    for i, (send, _, _) in enumerate(people):
        send(do="people", list=[ids[1 - i]])
    for i, (_, wait, _) in enumerate(people):
        wait("person", id=ids[1 - i], way="relay")
    for i, (send, _, _) in enumerate(people):
        send(do="mic", on=True)
        people[1 - i][1]("person", id=ids[i], talks=True)
    for child in [people[0][2], people[1][2], server]:
        child.stdin.close()
        if child.wait(timeout=10) != 0:
            raise RuntimeError("Call did not exit cleanly")
    print("Both sides reported voice over the local relay.")
