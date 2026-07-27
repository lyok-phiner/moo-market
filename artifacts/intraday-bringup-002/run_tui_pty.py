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
finally:
    try:
        os.kill(pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        os.waitpid(pid, 0)
    except ChildProcessError:
        pass

with open("artifacts/intraday-bringup-002/tui-output.ansi", "wb") as f:
    f.write(output)

text = output.decode('utf-8', errors='replace')
for line in text.split('\n'):
    if 'INTRADAY_TRACE' in line:
        print(line)
