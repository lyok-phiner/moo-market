#!/usr/bin/env python3
"""Collect safe health evidence and create/verify/restore Moo operational backups."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
MAX_LOG_BYTES = 64 * 1024
MAX_LOG_LINES = 200
SECRET_LABELS = (
    "password", "passwd", "secret", "token", "api_key", "apikey",
    "authorization", "cookie", "session_key", "credential",
)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def file_metadata(path: Path) -> dict:
    if not path.exists() and not path.is_symlink():
        return {"path": str(path), "exists": False}
    metadata = path.lstat()
    kind = "symlink" if path.is_symlink() else "file" if path.is_file() else "directory" if path.is_dir() else "other"
    return {
        "path": str(path), "exists": True, "kind": kind,
        "size_bytes": metadata.st_size, "mode": oct(stat.S_IMODE(metadata.st_mode)),
    }


def run_version(path: Path) -> dict:
    if not path.is_file() or not os.access(path, os.X_OK):
        return {"path": str(path), "available": False}
    completed = subprocess.run([str(path), "--version"], text=True, capture_output=True, timeout=5)
    return {
        "path": str(path), "available": completed.returncode == 0,
        "identity": completed.stdout.strip()[:1024],
    }


def redact_line(line: str) -> str:
    words = line.split()
    redacted = []
    for word in words:
        lower = word.lower()
        separator = "=" if "=" in word else ":" if ":" in word else None
        if separator and any(lower.startswith(f"{label}{separator}") for label in SECRET_LABELS):
            redacted.append(word.split(separator, 1)[0] + separator + "<redacted>")
        else:
            redacted.append(word)
    return " ".join(redacted)


def bounded_log_tail(path: Path) -> list[str]:
    if not path.is_file():
        return []
    with path.open("rb") as stream:
        size = path.stat().st_size
        stream.seek(max(0, size - MAX_LOG_BYTES))
        text = stream.read(MAX_LOG_BYTES).decode("utf-8", errors="replace")
    return [redact_line(line)[:2048] for line in text.splitlines()[-MAX_LOG_LINES:]]


def snapshot(args: argparse.Namespace) -> dict:
    socket = Path(args.socket)
    state = Path(args.state)
    prefs = Path(args.preferences)
    log = Path(args.log)
    daemon = Path(args.daemon_bin)
    tui = Path(args.tui_bin)
    socket_meta = file_metadata(socket)
    if socket_meta.get("exists"):
        socket_meta["is_socket"] = stat.S_ISSOCK(socket.lstat().st_mode)
    return {
        "schema_version": 1,
        "captured_epoch": int(time.time()),
        "repository_commit": subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, capture_output=True
        ).stdout.strip(),
        "binaries": {"daemon": run_version(daemon), "tui": run_version(tui)},
        "runtime": {
            "opend_endpoint": f"{args.opend_host}:{args.opend_port}",
            "ipc_socket": socket_meta,
            "subscription_state": file_metadata(state),
            "tui_preferences": file_metadata(prefs),
            "daemon_log": file_metadata(log),
        },
        "health_model": {
            "daemon": "inspect process/PID and startup identity",
            "opend": "inspect DaemonStatus.opend: Ready/Connecting/Backoff/Disconnected/ShuttingDown",
            "ipc": "private Unix socket plus read-only GetStatus/TUI probe",
            "startup_feed": "Success/NotRun/Failed",
            "tui": "Healthy/Reconnecting/Stalled/Recovering",
            "tasks": "owned supervisor/router/drain/startup/live tasks with shutdown path",
            "resources": "compare RSS/FD/thread/free-space evidence with soak baseline",
        },
    }


def write_json(path: Path, value: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def support_bundle(args: argparse.Namespace) -> None:
    destination = Path(args.output).resolve()
    if destination.exists():
        raise RuntimeError(f"output already exists: {destination}")
    destination.mkdir(parents=True)
    snap = snapshot(args)
    write_json(destination / "health-snapshot.json", snap)
    lines = bounded_log_tail(Path(args.log))
    if lines:
        (destination / "daemon-log-tail.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    inventory = {}
    for path in sorted(destination.iterdir()):
        if path.is_file():
            inventory[path.name] = {"sha256": sha256(path), "size_bytes": path.stat().st_size}
    write_json(destination / "bundle-manifest.json", {"schema_version": 1, "files": inventory})


def backup_sources(args: argparse.Namespace) -> list[tuple[str, Path, str]]:
    return [
        ("config", Path(args.config), "toml"),
        ("subscription-state", Path(args.state), "json"),
        ("tui-preferences", Path(args.preferences), "json"),
    ]


def validate_content(path: Path, kind: str) -> None:
    if kind == "json":
        json.loads(path.read_text(encoding="utf-8"))
    elif kind == "toml":
        import tomllib
        with path.open("rb") as stream:
            tomllib.load(stream)


def create_backup(args: argparse.Namespace) -> None:
    destination = Path(args.output).resolve()
    if destination.exists():
        raise RuntimeError(f"output already exists: {destination}")
    (destination / "files").mkdir(parents=True)
    entries = []
    for name, source, kind in backup_sources(args):
        if not source.is_file():
            entries.append({"name": name, "source": str(source), "present": False, "kind": kind})
            continue
        validate_content(source, kind)
        target = destination / "files" / source.name
        shutil.copy2(source, target)
        os.chmod(target, 0o600)
        entries.append({
            "name": name, "source": str(source), "present": True, "kind": kind,
            "file": str(target.relative_to(destination)), "sha256": sha256(target),
            "size_bytes": target.stat().st_size,
        })
    write_json(destination / "backup-manifest.json", {"schema_version": 1, "entries": entries})
    verify_backup_path(destination)


def verify_backup_path(directory: Path) -> dict:
    manifest = json.loads((directory / "backup-manifest.json").read_text(encoding="utf-8"))
    for entry in manifest["entries"]:
        if not entry["present"]:
            continue
        path = directory / entry["file"]
        if not path.is_file() or sha256(path) != entry["sha256"]:
            raise RuntimeError(f"backup checksum mismatch: {entry['name']}")
        validate_content(path, entry["kind"])
    return manifest


def restore_backup(args: argparse.Namespace) -> None:
    directory = Path(args.backup).resolve()
    manifest = verify_backup_path(directory)
    selected = next((entry for entry in manifest["entries"] if entry["name"] == args.item), None)
    if selected is None or not selected["present"]:
        raise RuntimeError(f"backup item unavailable: {args.item}")
    destination = Path(args.destination).resolve()
    if destination.exists() and not args.force:
        raise RuntimeError("destination exists; use --force after preserving current evidence")
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_name(f".{destination.name}.restore-{os.getpid()}")
    shutil.copyfile(directory / selected["file"], temporary)
    os.chmod(temporary, 0o600)
    validate_content(temporary, selected["kind"])
    if sha256(temporary) != selected["sha256"]:
        temporary.unlink(missing_ok=True)
        raise RuntimeError("restored temporary checksum mismatch")
    os.replace(temporary, destination)


def add_common(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--daemon-bin", default=str(ROOT / "target/debug/moo-daemon"))
    parser.add_argument("--tui-bin", default=str(ROOT / "target/debug/moo-tui"))
    parser.add_argument("--opend-host", default=os.getenv("MOO_OPEND_HOST", "127.0.0.1"))
    parser.add_argument("--opend-port", default=os.getenv("MOO_OPEND_PORT", "11111"))
    parser.add_argument("--socket", default=os.getenv("MOO_IPC_SOCKET_PATH", "/tmp/moo.sock"))
    parser.add_argument("--state", default=os.getenv("MOO_SUBSCRIPTION_STATE_PATH", "data/subscriptions.json"))
    parser.add_argument("--preferences", default=os.getenv("MOO_TUI_PREFS_PATH", "data/tui_preferences.json"))
    parser.add_argument("--config", default=os.getenv("MOO_CONFIG_PATH", "config/moo.toml"))
    parser.add_argument("--log", default=os.getenv("MOO_DEV_DAEMON_LOG", "/tmp/moo-dev-daemon.log"))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    snapshot_parser = subparsers.add_parser("snapshot")
    add_common(snapshot_parser)
    snapshot_parser.add_argument("--output", required=True)
    bundle_parser = subparsers.add_parser("support-bundle")
    add_common(bundle_parser)
    bundle_parser.add_argument("--output", required=True)
    backup_parser = subparsers.add_parser("backup-create")
    add_common(backup_parser)
    backup_parser.add_argument("--output", required=True)
    verify_parser = subparsers.add_parser("backup-verify")
    verify_parser.add_argument("--backup", required=True)
    restore_parser = subparsers.add_parser("backup-restore")
    restore_parser.add_argument("--backup", required=True)
    restore_parser.add_argument("--item", choices=["config", "subscription-state", "tui-preferences"], required=True)
    restore_parser.add_argument("--destination", required=True)
    restore_parser.add_argument("--force", action="store_true")
    args = parser.parse_args()
    try:
        if args.command == "snapshot":
            write_json(Path(args.output), snapshot(args))
        elif args.command == "support-bundle":
            support_bundle(args)
        elif args.command == "backup-create":
            create_backup(args)
        elif args.command == "backup-verify":
            verify_backup_path(Path(args.backup).resolve())
        else:
            restore_backup(args)
        return 0
    except (OSError, ValueError, RuntimeError, json.JSONDecodeError) as error:
        print(f"operational-readiness: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
