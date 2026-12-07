#!/usr/bin/env python3
import glob
import os
import sys
import time
import termios
import tty

LOG_FILE = "/mnt/storage/android16/live_boot_stream.log"

def find_acm_port():
    ports = glob.glob("/dev/ttyACM*")
    if ports:
        return sorted(ports)[0]
    return None

def main():
    print(f"[*] USB Stream Reader started (logging to {LOG_FILE})", flush=True)
    while True:
        port = find_acm_port()
        if not port:
            time.sleep(0.3)
            continue

        print(f"[+] Detected {port}! Opening raw live stream...", flush=True)
        fd = None
        try:
            fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
            # Configure serial port: 115200 8N1 raw mode
            tty.setraw(fd)
            attrs = termios.tcgetattr(fd)
            attrs[2] |= termios.CLOCAL | termios.CREAD  # Enable receiver, ignore modem control lines
            attrs[2] &= ~termios.CRTSCTS                # Disable RTS/CTS flow control
            termios.tcsetattr(fd, termios.TCSANOW, attrs)

            with open(LOG_FILE, "ab", buffering=0) as log:
                ts = time.strftime("%Y-%m-%d %H:%M:%S")
                header = f"\n\n=== [LIVE BOOT STREAM CONNECTED: {port} at {ts}] ===\n".encode("utf-8")
                log.write(header)
                sys.stdout.buffer.write(header)
                sys.stdout.flush()

                while True:
                    try:
                        chunk = os.read(fd, 4096)
                        if not chunk:
                            time.sleep(0.02)
                            continue
                        log.write(chunk)
                        sys.stdout.buffer.write(chunk)
                        sys.stdout.flush()
                    except BlockingIOError:
                        time.sleep(0.02)
                        continue
                    except OSError as e:
                        print(f"\n[!] Device read error: {e}", flush=True)
                        break
        except PermissionError:
            print(f"[!] Permission denied on {port}! Retrying in 1s...", flush=True)
            time.sleep(1.0)
        except Exception as e:
            print(f"\n[!] Stream closed: {e}", flush=True)
            time.sleep(0.5)
        finally:
            if fd is not None:
                try:
                    os.close(fd)
                except Exception:
                    pass

        print("[*] Device disconnected. Waiting for next boot...", flush=True)
        time.sleep(1.0)

if __name__ == "__main__":
    main()
