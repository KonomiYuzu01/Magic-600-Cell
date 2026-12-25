"""The process that the subscription's client starts as its MCP server (serve.py). It carries lines between the client's pipes and the
driver, at the address in its argument and with the key in K2_RELAY, and knows nothing of what they say. It ends when either
side does. Standard library only.
"""
from __future__ import annotations

import os
import sys
import threading
from multiprocessing.connection import Client


def main(address: str) -> None:
    with Client(address, authkey=bytes.fromhex(os.environ["K2_RELAY"])) as line:
        def back() -> None:
            try:
                while True:
                    sys.stdout.buffer.write(line.recv_bytes() + b"\n")
                    sys.stdout.buffer.flush()
            except (EOFError, OSError):
                os._exit(0)
        threading.Thread(target=back, daemon=True).start()
        for text in sys.stdin.buffer:
            line.send_bytes(text)


if __name__ == "__main__":
    main(sys.argv[1])
