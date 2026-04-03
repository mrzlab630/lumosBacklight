#!/usr/bin/env python3
import os
import select
import sys
import termios
import time


BAUD = termios.B115200
EXPECTED_INFO = "INFO SCREEN_BACKLIGHT 2"


def configure_port(fd: int) -> None:
    attrs = termios.tcgetattr(fd)
    attrs[0] = 0
    attrs[1] = 0
    attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
    attrs[3] = 0
    attrs[4] = BAUD
    attrs[5] = BAUD
    termios.tcflush(fd, termios.TCIOFLUSH)
    termios.tcsetattr(fd, termios.TCSANOW, attrs)


def read_line(fd: int, timeout: float) -> str:
    deadline = time.monotonic() + timeout
    chunks = []
    while time.monotonic() < deadline:
        remaining = max(0.0, deadline - time.monotonic())
        ready, _, _ = select.select([fd], [], [], remaining)
        if not ready:
            continue
        data = os.read(fd, 256)
        if not data:
            continue
        chunks.append(data)
        if b"\n" in data:
            break
    if not chunks:
        raise TimeoutError("device did not answer")
    return b"".join(chunks).decode("utf-8", errors="replace").splitlines()[0].strip()


def write_command(fd: int, command: str) -> str:
    termios.tcflush(fd, termios.TCIFLUSH)
    os.write(fd, f"{command}\n".encode("utf-8"))
    return read_line(fd, 2.0)


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <serial-port>", file=sys.stderr)
        return 2

    fd = os.open(sys.argv[1], os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    try:
        configure_port(fd)
        time.sleep(2.2)
        try:
            banner = read_line(fd, 2.0)
        except TimeoutError:
            banner = ""
        info = write_command(fd, "INFO")
        before = write_command(fd, "GET")
        time.sleep(0.5)
        ack = write_command(fd, "SET 1 180 255 64 16 2 140 12")
        if ack != "OK":
            time.sleep(0.4)
            ack = write_command(fd, "SET 1 180 255 64 16 2 140 12")
        after = write_command(fd, "GET")
        shutdown = write_command(fd, "SET 0 180 255 64 16 2 140 12")

        print(f"BANNER: {banner or '<none>'}")
        print(f"INFO: {info}")
        print(f"STATE_BEFORE: {before}")
        print(f"SET_ACK: {ack}")
        print(f"STATE_AFTER: {after}")
        print(f"POWER_OFF_ACK: {shutdown}")

        if info != EXPECTED_INFO:
            return 1
        if not before.startswith("STATE "):
            return 1
        if ack != "OK":
            return 1
        if after != "STATE 1 180 255 64 16 2 140 12":
            return 1
        if shutdown != "OK":
            return 1
        return 0
    finally:
        os.close(fd)


if __name__ == "__main__":
    raise SystemExit(main())
