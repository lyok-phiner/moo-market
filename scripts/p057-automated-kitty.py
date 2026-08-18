#!/usr/bin/env python3
"""P057 non-interactive real-Kitty repeated-live acceptance harness."""
from __future__ import annotations
import argparse, json, os, pathlib, re, shutil, signal, subprocess, sys, time
from datetime import datetime, timezone

ROOT = pathlib.Path(__file__).resolve().parents[1]
KITTY = os.environ.get("KITTY_BIN", "kitty")

def run(cmd, **kw):
    return subprocess.run(cmd, cwd=ROOT, text=True, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, **kw)

def kitty(socket, *args, check=True):
    return subprocess.run([KITTY, "@", "--to", f"unix:{socket}", *args],
                          cwd=ROOT, text=True, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, check=check)

def wait_file(path, timeout):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if path.exists(): return True
        time.sleep(.1)
    return False

def status(socket):
    p = run([str(ROOT / "target/debug/moo-daemon"), "status"])
    # status uses the configured socket; retain textual evidence even if JSON
    return p.stdout

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--output", default=None)
    ap.add_argument("--timeout", type=float, default=180)
    ap.add_argument("--semantic-settings-path", default=None)
    ap.add_argument("--preserve-on-acceptance", action="store_true", help="capture Kitty state at 8/8 and leave the TUI open")
    args = ap.parse_args()
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out = pathlib.Path(args.output) if args.output else ROOT / "artifacts" / "P057" / f"automated-kitty-{stamp}"
    out = out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    socket = os.environ.get("MOO_IPC_SOCKET_PATH", "/tmp/moo.sock")
    kitty_socket = os.environ.get("P057_KITTY_SOCKET", f"/tmp/p057-kitty-{os.getuid()}.sock")
    kitty_log = out / "kitty.log"
    pidfile = out / "daemon.pid"
    env = os.environ.copy()
    env.update({"MOO_IPC_SOCKET_PATH": socket, "MOO_WATCHLIST_GROUP": "RustTest",
                "MOO_DEV_KEEP_DAEMON": "1", "MOO_DEV_TEST_EXIT_AFTER": "ready",
                "MOO_RUNTIME_MODE": "live", "MOO_DEV_SKIP_BUILD": os.environ.get("MOO_DEV_SKIP_BUILD", "0")})
    # Start/reuse one daemon through the canonical launcher. It exits after
    # readiness but KEEP_DAEMON leaves the selected daemon alive.
    ready = subprocess.run([str(ROOT / "scripts/run/run-tui.sh")], cwd=ROOT, env=env,
                           text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    (out / "daemon-launcher.log").write_text(ready.stdout)
    if ready.returncode:
        raise SystemExit(f"daemon launcher failed ({ready.returncode}); see {out}/daemon-launcher.log")
    m = re.search(r"(?:started|reusing healthy existing moo-daemon pid=)(?: pid=)?(\d+)", ready.stdout)
    if not m:
        # Canonical launcher exports no PID in the output in all versions;
        # status is the authoritative identity.
        sp = run([str(ROOT / "target/debug/moo-daemon"), "status"])
        m = re.search(r"^pid=(\d+)$", sp.stdout, re.M)
    if not m: raise SystemExit("could not determine daemon PID")
    daemon_pid = int(m.group(1)); pidfile.write_text(str(daemon_pid) + "\n")
    (out / "daemon-status-before.txt").write_text(status(socket))
    hello = run([str(ROOT / "target/debug/moo-daemon"), "status"]).stdout
    (out / "daemon-status-raw.txt").write_text(hello)
    build = {}
    for name in ("moo-daemon", "moo-tui"):
        p = ROOT / "target/debug" / name
        build[name] = {"path": str(p), "sha256": run(["sha256sum", str(p)]).stdout.split()[0],
                       "version": run([str(p), "--version"]).stdout.strip()}
    (out / "build-identity.json").write_text(json.dumps(build, indent=2) + "\n")
    (out / "exact-tui-command.txt").write_text("moo-tui --mode live --group RustTest --socket /tmp/moo.sock\n")

    # Dedicated Kitty instance, remote-controlled but not interactive.
    # Reuse the already-started dedicated Kitty when supplied by the agent;
    # otherwise create exactly one dedicated instance for this harness.
    if subprocess.run([KITTY, "@", "--to", f"unix:{kitty_socket}", "ls"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode != 0:
        subprocess.Popen([KITTY, "--listen-on", f"unix:{kitty_socket}", "-o", "allow_remote_control=yes",
                          "--title", "p057-automated"], stdout=kitty_log.open("w"), stderr=subprocess.STDOUT)
    end = time.monotonic() + 15
    while time.monotonic() < end:
        p = subprocess.run([KITTY, "@", "--to", f"unix:{kitty_socket}", "ls"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if p.returncode == 0: break
        time.sleep(.2)
    else: raise SystemExit("dedicated Kitty remote control did not become ready")
    (out / "kitty-ls.json").write_text(kitty(kitty_socket, "ls").stdout)
    (out / "terminal-contract.txt").write_text("TERM=xterm-kitty; real PTY; Kitty graphics via dedicated Kitty instance\n")

    all_runs = []
    for n in range(1, 5):
        rd = out / f"run-{n}"; rd.mkdir()
        trace = rd / "tui.stderr"; childpid = rd / "tui.pid"; stdout = rd / "tui.stdout"
        before = status(socket); (rd / "daemon-status-before.txt").write_text(before)
        command = (f"printf '%s\\n' $$ > {childpid}; export TERM=xterm-kitty; "
                   f"exec {ROOT}/target/debug/moo-tui --mode live --group RustTest --socket {socket}")
        # stderr is captured; stdout remains the real Kitty PTY. The command
        # after exec is exactly the required live invocation.
        launch_env = ["--env", "TERM=xterm-kitty", "--env", "MOO_TIMELINE_REFRESH_TRACE=1", "--env", "MOO_STDOUT_TRACE=1"]
        if args.semantic_settings_path:
            launch_env += ["--env", f"MOO_SEMANTIC_SETTINGS_PATH={args.semantic_settings_path}"]
        kitty(kitty_socket, "launch", "--type=os-window", "--title", f"p057-run-{n}",
              "--cwd", str(ROOT), *launch_env, "bash", "-lc", f"{command} 2>{trace}")
        started = time.monotonic(); sent = False
        cpu = []
        accepted = {"rs": set(), "intraday": set()}
        all_milestones = []
        duplicate_milestones = []
        later_milestones = []
        expected_slots = {0, 1, 2, 3}
        expected_symbols = {"GTLB", "NOW", "PATH", "ORCL"}
        acceptance_elapsed = None
        while time.monotonic() - started < args.timeout:
            text = trace.read_text(errors="replace") if trace.exists() else ""
            current = []
            for line in text.splitlines():
                match = re.search(r'P003_CHART_MILESTONE.*?stage="FIRST_VISIBLE".*?slot=(\d+).*?symbol=([^ ]+).*?chart_type="([^"]+)"', line)
                if match:
                    event = {"slot": int(match.group(1)), "symbol": match.group(2), "chart_type": match.group(3), "line": line}
                    if event not in all_milestones:
                        all_milestones.append(event)
                        kind = event["chart_type"].lower()
                        if kind in accepted and event["slot"] in expected_slots and event["symbol"].removeprefix("US.") in expected_symbols and event["slot"] not in accepted[kind]:
                            accepted[kind].add(event["slot"])
                        elif acceptance_elapsed is None:
                            duplicate_milestones.append(event)
                        else:
                            later_milestones.append(event)
            total = len(accepted["rs"]) + len(accepted["intraday"])
            try:
                pid = int(childpid.read_text())
                ps = subprocess.run(["ps", "-o", "%cpu=,rss=,stat=", "-p", str(pid)], text=True, stdout=subprocess.PIPE).stdout.strip()
                if ps: cpu.append({"elapsed_s": time.monotonic()-started, "ps": ps})
            except (OSError, ValueError): pass
            if len(accepted["rs"]) == 4 and len(accepted["intraday"]) == 4:
                acceptance_elapsed = acceptance_elapsed or (time.monotonic() - started)
                # FIRST_VISIBLE is only an application-side frame milestone.
                # Capture independent Kitty evidence immediately at acceptance
                # before any quit key is injected.
                (rd / "acceptance-kitty-ls.json").write_text(kitty(kitty_socket, "ls").stdout)
                (rd / "acceptance-terminal-text.txt").write_text(kitty(kitty_socket, "get-text", "--match", f"title:p057-run-{n}", "--extent=all").stdout)
                if shutil.which("gnome-screenshot"):
                    subprocess.run(["gnome-screenshot", "-f", str(rd / "acceptance-screen.png")], check=False)
                if args.preserve_on_acceptance:
                    (rd / "PRESERVED_ON_ACCEPTANCE").write_text("q not injected; inspect Kitty state before manual cleanup\n")
                    sent = False
                else:
                    time.sleep(0.25); kitty(kitty_socket, "send-key", "--match", f"title:p057-run-{n}", "q", check=False); sent = True
                break
            # Acceptance/timeout rule: never inject q before model readiness.
            if time.monotonic() - started >= args.timeout:
                kitty(kitty_socket, "send-text", "--match", f"title:p057-run-{n}", "q", check=False); sent = True; break
            time.sleep(.25)
        if not sent and not args.preserve_on_acceptance:
            kitty(kitty_socket, "send-key", "--match", f"title:p057-run-{n}", "q", check=False); sent = True
        if args.preserve_on_acceptance:
            # Do not wait for or terminate the preserved TUI. This mode is a
            # single-run forensic hold and intentionally stops here.
            (out / "PRESERVED_ON_ACCEPTANCE").write_text(f"run {n}; inspect acceptance artifacts before q\n")
            break
        deadline = time.monotonic()+15
        while time.monotonic()<deadline and childpid.exists():
            try:
                if not pathlib.Path(f"/proc/{int(childpid.read_text())}").exists(): break
            except (OSError, ValueError): break
            time.sleep(.2)
        text = trace.read_text(errors="replace") if trace.exists() else ""
        (rd / "cpu-samples.json").write_text(json.dumps(cpu, indent=2)+"\n")
        (rd / "first-visible-milestones.json").write_text(json.dumps({
            "accepted": {key: sorted(value) for key, value in accepted.items()},
            "all": all_milestones,
            "duplicates_before_acceptance": duplicate_milestones,
            "later_after_acceptance": later_milestones,
        }, indent=2)+"\n")
        (rd / "daemon-status-after.txt").write_text(status(socket))
        metrics = {"run": n, "daemon_pid": daemon_pid, "attach_ids": re.findall(r"attach_id=([^ ]+)", text),
                   "first_visible_total": len(accepted["rs"]) + len(accepted["intraday"]),
                   "intraday_first_visible": len(accepted["intraday"]),
                   "rs_first_visible": len(accepted["rs"]),
                   "all_first_visible_milestones": len(all_milestones),
                   "duplicate_milestones": len(duplicate_milestones),
                   "later_milestones": len(later_milestones),
                   "accepted_slots": {key: sorted(value) for key, value in accepted.items()},
                   "sent_quit": sent, "attach_to_8of8_s": acceptance_elapsed}
        (rd / "metrics.json").write_text(json.dumps(metrics, indent=2)+"\n")
        all_runs.append(metrics)
        if metrics["first_visible_total"] < 8:
            (out / "STOPPED_ON_FAILURE").write_text(f"run {n} did not reach 8/8\n")
            break
    (out / "summary.json").write_text(json.dumps({"daemon_pid": daemon_pid, "runs": all_runs}, indent=2)+"\n")
    (out / "daemon-status-final.txt").write_text(status(socket))
    print(out)
    return 0 if len(all_runs)==4 and all(x["first_visible_total"]>=8 for x in all_runs) else 1

if __name__ == "__main__": raise SystemExit(main())
