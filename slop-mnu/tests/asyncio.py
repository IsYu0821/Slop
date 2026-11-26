import asyncio
import faulthandler
import gc
import os
import signal
import socket
import sys
import time


def repeats():
    try:
        with open("/mntpy/repeats.txt") as f:
            return max(1, int(f.read().strip()))
    except (OSError, ValueError):
        return 1


REPEATS = repeats()
started = time.monotonic()
faulthandler.dump_traceback_later(max(90, REPEATS * 30 + 90), exit=True)


def log(message):
    os.write(2, ("t=%.3f %s\n" % (time.monotonic() - started, message)).encode())


def fd_count():
    return len(os.listdir("/proc/self/fd"))


def futex_waiters():
    try:
        with open("/proc/slop-stats") as f:
            for line in f:
                fields = line.split()
                if len(fields) >= 2 and fields[0] == "futex_waiters":
                    return int(fields[1])
    except (OSError, ValueError):
        return None
    return None


async def worker(index):
    await asyncio.sleep(0.002)
    return index


async def core_primitives():
    loop = asyncio.get_running_loop()
    assert not loop.is_closed()
    future = loop.create_future()
    future.set_result(42)
    assert await future == 42
    task = asyncio.create_task(worker(7))
    assert isinstance(task, asyncio.Task)
    assert await task == 7
    values = await asyncio.gather(*(worker(i) for i in range(8)))
    assert values == list(range(8))
    await asyncio.sleep(0.002)

    sleeper = asyncio.create_task(asyncio.sleep(5))
    try:
        await asyncio.wait_for(sleeper, 0.02)
    except asyncio.TimeoutError:
        pass
    else:
        raise AssertionError("timeout did not fire")
    assert sleeper.cancelled()

    event = asyncio.Event()
    waiter = asyncio.create_task(event.wait())
    await asyncio.sleep(0)
    waiter.cancel()
    try:
        await waiter
    except asyncio.CancelledError:
        pass
    else:
        raise AssertionError("cancellation did not propagate")

    queue = asyncio.Queue(maxsize=1)
    await queue.put("queued")
    assert await queue.get() == "queued"
    queue.task_done()
    await queue.join()

    lock = asyncio.Lock()
    async with lock:
        await asyncio.sleep(0)

    ready = False
    condition = asyncio.Condition()

    async def condition_waiter():
        nonlocal ready
        async with condition:
            await condition.wait_for(lambda: ready)

    condition_task = asyncio.create_task(condition_waiter())
    await asyncio.sleep(0)
    async with condition:
        ready = True
        condition.notify_all()
    await condition_task

    semaphore = asyncio.Semaphore(1)
    async with semaphore:
        await asyncio.sleep(0)

    soon = asyncio.get_running_loop().create_future()
    loop.call_soon(soon.set_result, "soon")
    assert await soon == "soon"
    later = loop.create_future()
    loop.call_later(0.002, later.set_result, "later")
    assert await later == "later"
    await asyncio.sleep(0)
    assert asyncio.all_tasks(loop) == {asyncio.current_task(loop)}


async def tcp_echo():
    async def handle(reader, writer):
        data = await reader.readexactly(3)
        data += await reader.readexactly(4)
        writer.write(b"tcp:" + data)
        await writer.drain()
        writer.close()
        await writer.wait_closed()

    server = await asyncio.start_server(handle, "127.0.0.1", 0)
    port = server.sockets[0].getsockname()[1]
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    writer.write(b"pay")
    await writer.drain()
    await asyncio.sleep(0.002)
    writer.write(b"load")
    await writer.drain()
    data = await asyncio.wait_for(reader.readexactly(11), 5)
    assert await asyncio.wait_for(reader.read(1), 5) == b""
    writer.close()
    await writer.wait_closed()
    server.close()
    await server.wait_closed()
    assert data == b"tcp:payload"


async def unix_echo():
    path = "/tmp/asyncio-echo.sock"
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass

    async def handle(reader, writer):
        data = await reader.readexactly(3)
        data += await reader.readexactly(4)
        writer.write(b"unix:" + data)
        await writer.drain()
        writer.close()
        await writer.wait_closed()

    server = await asyncio.start_unix_server(handle, path)
    try:
        reader, writer = await asyncio.open_unix_connection(path)
        writer.write(b"pay")
        await writer.drain()
        await asyncio.sleep(0.002)
        writer.write(b"load")
        await writer.drain()
        data = await asyncio.wait_for(reader.readexactly(12), 5)
        assert await asyncio.wait_for(reader.read(1), 5) == b""
        writer.close()
        await writer.wait_closed()
        assert data == b"unix:payload"
    finally:
        server.close()
        await server.wait_closed()
        try:
            os.unlink(path)
        except FileNotFoundError:
            pass


async def connection_refusal():
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
    sock.close()
    try:
        await asyncio.wait_for(asyncio.open_connection("127.0.0.1", port), 2)
    except ConnectionRefusedError:
        return
    raise AssertionError("connection refusal did not propagate")


async def fd_registration():
    loop = asyncio.get_running_loop()
    read_sock, write_sock = socket.socketpair()
    read_sock.setblocking(False)
    write_sock.setblocking(False)
    readable = asyncio.Event()
    writable = asyncio.Event()
    received = []

    def on_read():
        received.append(read_sock.recv(16))
        readable.set()

    def on_write():
        writable.set()

    loop.add_reader(read_sock.fileno(), on_read)
    loop.add_writer(write_sock.fileno(), on_write)
    try:
        await asyncio.wait_for(writable.wait(), 2)
        assert write_sock.send(b"fd-ready") == 8
        await asyncio.wait_for(readable.wait(), 2)
        assert received == [b"fd-ready"]
    finally:
        loop.remove_reader(read_sock.fileno())
        loop.remove_writer(write_sock.fileno())
        read_sock.close()
        write_sock.close()


async def signal_handling():
    loop = asyncio.get_running_loop()
    received = asyncio.Event()
    loop.add_signal_handler(signal.SIGUSR1, received.set)
    try:
        loop.call_later(0.002, os.kill, os.getpid(), signal.SIGUSR1)
        await asyncio.wait_for(received.wait(), 2)
    finally:
        loop.remove_signal_handler(signal.SIGUSR1)


async def subprocess_io():
    process = await asyncio.create_subprocess_exec(
        sys.executable,
        "-c",
        "import sys; data=sys.stdin.buffer.read(); sys.stdout.buffer.write(b'proc:'+data)",
        stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE,
        stderr=asyncio.subprocess.STDOUT,
    )
    output, _ = await asyncio.wait_for(process.communicate(b"payload"), 20)
    assert process.returncode == 0 and output == b"proc:payload", (process.returncode, output)


async def subprocess_cancel():
    process = await asyncio.create_subprocess_exec(
        sys.executable,
        "-c",
        "import time; time.sleep(30)",
        stdin=asyncio.subprocess.DEVNULL,
        stdout=asyncio.subprocess.DEVNULL,
        stderr=asyncio.subprocess.DEVNULL,
    )
    try:
        await asyncio.wait_for(process.wait(), 0.05)
    except asyncio.TimeoutError:
        pass
    else:
        raise AssertionError("subprocess timeout did not fire")
    if process.returncode is None:
        process.terminate()
    await asyncio.wait_for(process.wait(), 5)
    assert process.returncode != 0


async def main():
    log("ASYNCIO import ok")
    baseline_fds = fd_count()
    baseline_waiters = futex_waiters()
    for iteration in range(REPEATS):
        await core_primitives()
        await tcp_echo()
        await unix_echo()
        await connection_refusal()
        await fd_registration()
        await signal_handling()
        await subprocess_io()
        await subprocess_cancel()
        if iteration == 0:
            log("ASYNCIO tasks tcp unix cancellation fd signal subprocess ok")
        if (iteration + 1) % 10 == 0 or iteration + 1 == REPEATS:
            log("ASYNCIO repeat %d/%d ok" % (iteration + 1, REPEATS))
    gc.collect()
    await asyncio.sleep(0.05)
    assert asyncio.all_tasks() == {asyncio.current_task()}
    assert fd_count() == baseline_fds, (baseline_fds, fd_count())
    if baseline_waiters is not None:
        assert futex_waiters() == baseline_waiters, (baseline_waiters, futex_waiters())
    log("ASYNCIO leak check ok fds=%d waiters=%s" % (fd_count(), futex_waiters()))


try:
    close_loop = asyncio.new_event_loop()
    close_loop.run_until_complete(asyncio.sleep(0))
    close_loop.close()
    assert close_loop.is_closed()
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
