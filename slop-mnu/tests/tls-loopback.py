#!/usr/bin/env python3
"""TLS loopback test for Slop (Track 3).
Runs a TLS server and client in-process (threads) over 127.0.0.1.
Validates: entropy/urandom, CA load, TLS handshake (TLSv1.2+),
hostname validation, hostname mismatch rejection, connection refusal,
partial I/O with byte-exact echo, and clean shutdown.
Prints TLSSTEP lines; exits nonzero on any failure.
"""
import sys
import os
import socket
import threading
import time

CERTDIR = "/mntpy/tls"
fails = 0
t0 = time.monotonic()


def log(m):
    os.write(2, ("t=%.1f %s\n" % (time.monotonic() - t0, m)).encode() + b"\n")


def step(name, ok, detail=""):
    global fails
    if ok:
        log("TLSSTEP %s ok %s" % (name, detail))
    else:
        fails += 1
        log("TLSSTEP %s FAIL %s" % (name, detail))


def server():
    import ssl
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(CERTDIR + "/srv-cert.pem", CERTDIR + "/srv-key.pem")
    ls = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    ls.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    ls.bind(("127.0.0.1", 18443))
    ls.listen(5)
    log("server listen")
    for _ in range(6):
        try:
            c, _ = ls.accept()
            sc = ctx.wrap_socket(c, server_side=True)
            data = sc.recv(100)
            sc.sendall(b"reply:" + data)
            sc.shutdown(socket.SHUT_RDWR)
            sc.close()
        except BaseException as e:
            log("server exc %r" % e)
    ls.close()


def main():
    import ssl
    threading.Thread(target=server, daemon=True).start()
    time.sleep(1)
    # entropy / urandom
    try:
        r = os.urandom(64)
        step("urandom", len(r) == 64 and len(set(r)) > 1)
    except BaseException as e:
        step("urandom", False, repr(e))
    # valid handshake + hostname + CA
    try:
        ctx = ssl.create_default_context(cafile=CERTDIR + "/ca-cert.pem")
        ctx.check_hostname = True
        s = socket.create_connection(("127.0.0.1", 18443), timeout=10)
        sc = ctx.wrap_socket(s, server_hostname="localhost")
        ok = sc.version() in ("TLSv1.2", "TLSv1.3")
        ciph = sc.cipher()
        ciph_name = "?"
        if isinstance(ciph, tuple) and len(ciph) > 0:
            ciph_name = str(ciph[0])
        detail = "%s %s" % (sc.version(), ciph_name)
        sc.sendall(b"hello-valid")
        data = sc.recv(100)
        ok = ok and data == b"reply:hello-valid"
        sc.close()
        step("valid-hs", ok, detail)
    except BaseException as e:
        step("valid-hs", False, repr(e))
    # hostname mismatch must fail verification
    try:
        ctx = ssl.create_default_context(cafile=CERTDIR + "/ca-cert.pem")
        ctx.check_hostname = True
        s = socket.create_connection(("127.0.0.1", 18443), timeout=10)
        try:
            sc = ctx.wrap_socket(s, server_hostname="wronghost.example")
            sc.recv(1)
            sc.close()
            step("hostname-mismatch", False, "accepted bad host")
        except ssl.SSLCertVerificationError:
            s.close()
            step("hostname-mismatch", True, "rejected")
        except BaseException as e:
            try:
                s.close()
            except Exception:
                pass
            step("hostname-mismatch", False, repr(e))
    except BaseException as e:
        step("hostname-mismatch", False, repr(e))
    # connection refused
    try:
        s = socket.create_connection(("127.0.0.1", 18444), timeout=5)
        s.close()
        step("conn-refused", False, "connected unexpectedly")
    except (ConnectionRefusedError, OSError, TimeoutError):
        step("conn-refused", True, "refused")
    except BaseException as e:
        step("conn-refused", False, repr(e))
    # partial I/O, byte-exact echo
    try:
        ctx = ssl.create_default_context(cafile=CERTDIR + "/ca-cert.pem")
        ctx.check_hostname = False
        ctx.verify_mode = ssl.CERT_NONE
        s = socket.create_connection(("127.0.0.1", 18443), timeout=10)
        sc = ctx.wrap_socket(s, server_hostname="localhost")
        sc.sendall(b"A" * 10)
        got = b""
        while len(got) < 16:
            chunk = sc.recv(5)
            if not chunk:
                break
            got += chunk
        sc.close()
        step("partial-io", got == b"reply:" + b"A" * 10, "len=%d" % len(got))
    except BaseException as e:
        step("partial-io", False, repr(e))
    # clean shutdown marker
    if fails == 0:
        log("TLS done ok")
    else:
        log("TLS done fails=%d" % fails)
    return fails


if __name__ == "__main__":
    sys.exit(main())
