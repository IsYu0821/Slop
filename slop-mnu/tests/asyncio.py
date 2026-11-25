import asyncio
import faulthandler
import os
import sys
import time

faulthandler.dump_traceback_later(90, exit=True)
started = time.monotonic()


def log(message):
    os.write(2, ("t=%.3f %s\n" % (time.monotonic() - started, message)).encode())


async def worker(index):
    await asyncio.sleep(0.02)
    return index


async def tcp_echo():
    async def handle(reader, writer):
        data = await reader.read(4096)
        writer.write(b"tcp:" + data)
        await writer.drain()
        writer.close()

    server = await asyncio.start_server(handle, "127.0.0.1", 18461)
    reader, writer = await asyncio.open_connection("127.0.0.1", 18461)
    writer.write(b"payload")
    await writer.drain()
    data = await asyncio.wait_for(reader.read(4096), 10)
    writer.close()
    server.close()
    await server.wait_closed()
    if data != b"tcp:payload":
        raise AssertionError(data)


async def unix_echo():
    path = "/tmp/asyncio-echo.sock"
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass

    async def handle(reader, writer):
        data = await reader.read(4096)
        writer.write(b"unix:" + data)
        await writer.drain()
        writer.close()

    server = await asyncio.start_unix_server(handle, path)
    reader, writer = await asyncio.open_unix_connection(path)
    writer.write(b"payload")
    await writer.drain()
    data = await asyncio.wait_for(reader.read(4096), 10)
    writer.close()
    server.close()
    await server.wait_closed()
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass
    if data != b"unix:payload":
        raise AssertionError(data)


async def subprocess_io():
    process = await asyncio.create_subprocess_exec(
        "/mntpy/usr/bin/python3",
        "-c",
        "import sys; data=sys.stdin.buffer.read(); sys.stdout.buffer.write(b'proc:'+data)",
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.STDOUT,
    )
    output, _ = await asyncio.wait_for(process.communicate(b"payload"), 20)
    if process.returncode != 0 or output != b"proc:payload":
        raise AssertionError((process.returncode, output))


async def main():
    log("ASYNCIO import ok")
    values = await asyncio.gather(*(worker(i) for i in range(4)))
    if values != [0, 1, 2, 3]:
        raise AssertionError(values)
    await asyncio.sleep(0.01)
    try:
        await asyncio.wait_for(asyncio.sleep(5), 0.05)
    except asyncio.TimeoutError:
        pass
    else:
        raise AssertionError("timeout did not fire")
    log("ASYNCIO tasks ok")
    await tcp_echo()
    log("ASYNCIO tcp ok")
    await unix_echo()
    log("ASYNCIO unix ok")
    await subprocess_io()
    log("ASYNCIO subprocess ok")


try:
    asyncio.run(main())
except BaseException as error:
    import traceback

    traceback.print_exc()
    log("ASYNCIO failed: %r" % (error,))
    raise
else:
    log("ASYNCIO done ok")
finally:
    faulthandler.cancel_dump_traceback_later()
