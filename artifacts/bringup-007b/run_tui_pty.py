import os, pty, select, signal, sys, time

COMMAND = [
    "./target/debug/moo-tui",
    "--socket", "/tmp/moo.sock",
    "--group", "ETF",
]

ENV = os.environ.copy()
ENV["MOO_WATCHLIST_GROUP"] = "ETF"
ENV["MOO_RS_HEALTH_LOG"] = "1"
ENV["RUST_LOG"] = "info"

pid, master_fd = pty.fork()

if pid == 0:
    os.execvpe(COMMAND[0], COMMAND, ENV)

output = bytearray()
stderr_output = []
deadline = time.time() + 45

try:
    while time.time() < deadline:
        readable, _, _ = select.select([master_fd], [], [], 0.5)
        if master_fd in readable:
            try:
                data = os.read(master_fd, 65536)
            except OSError:
                break
            if not data:
                break
            output.extend(data)
            sys.stdout.buffer.write(data)
            sys.stdout.buffer.flush()
finally:
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    os.waitpid(pid, 0)

with open("artifacts/bringup-007b/tui-python-pty.ansi", "wb") as f:
    f.write(output)

# Also capture stderr separately via IPC
with open("artifacts/bringup-007b/tui-python-pty.log", "w") as f:
    f.write("PTY session completed\n")
    f.write(f"Output size: {len(output)} bytes\n")
