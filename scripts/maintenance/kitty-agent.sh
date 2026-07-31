#!/usr/bin/env bash
set -euo pipefail

# kitty-agent.sh
#
# A small control wrapper that gives an automation agent one stable entry point
# for starting, checking, using, and stopping a dedicated Kitty instance.
#
# Usage:
#   ./scripts/kitty-agent.sh start
#   ./scripts/kitty-agent.sh status
#   ./scripts/kitty-agent.sh run -- ./target/debug/moo
#   ./scripts/kitty-agent.sh shell
#   ./scripts/kitty-agent.sh screenshot [output.png]
#   ./scripts/kitty-agent.sh stop
#
# Optional environment variables:
#   KITTY_AGENT_SOCKET       default: /tmp/kitty-agent-${UID}.sock
#   KITTY_AGENT_TITLE        default: kitty-agent
#   KITTY_AGENT_CWD          default: current directory
#   KITTY_AGENT_LOG_DIR      default: /tmp/kitty-agent-${UID}
#   KITTY_AGENT_START_TIMEOUT default: 10
#   KITTY_AGENT_KEEP_OPEN    default: 1
#
# This script assumes the agent runs on the same machine and as the same user
# that owns the graphical desktop session.

KITTY_AGENT_SOCKET="${KITTY_AGENT_SOCKET:-/tmp/kitty-agent-${UID}.sock}"
KITTY_AGENT_TITLE="${KITTY_AGENT_TITLE:-kitty-agent}"
KITTY_AGENT_CWD="${KITTY_AGENT_CWD:-$PWD}"
KITTY_AGENT_LOG_DIR="${KITTY_AGENT_LOG_DIR:-/tmp/kitty-agent-${UID}}"
KITTY_AGENT_START_TIMEOUT="${KITTY_AGENT_START_TIMEOUT:-10}"
KITTY_AGENT_KEEP_OPEN="${KITTY_AGENT_KEEP_OPEN:-1}"

KITTY_BIN="${KITTY_BIN:-kitty}"
KITTY_REMOTE="${KITTY_REMOTE:-kitty}"

SOCKET_URI="unix:${KITTY_AGENT_SOCKET}"
PID_FILE="${KITTY_AGENT_LOG_DIR}/kitty.pid"
KITTY_LOG="${KITTY_AGENT_LOG_DIR}/kitty.log"
COMMAND_LOG="${KITTY_AGENT_LOG_DIR}/command.log"

mkdir -p "$KITTY_AGENT_LOG_DIR"

die() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

info() {
  printf '[kitty-agent] %s\n' "$*"
}

have() {
  command -v "$1" >/dev/null 2>&1
}

require_base_tools() {
  have "$KITTY_BIN" || die "Kitty executable not found: $KITTY_BIN"
}

remote() {
  "$KITTY_REMOTE" @ --to "$SOCKET_URI" "$@"
}

socket_ready() {
  [[ -S "$KITTY_AGENT_SOCKET" ]] && remote ls >/dev/null 2>&1
}

desktop_check() {
  case "$(uname -s)" in
    Linux)
      if [[ -z "${WAYLAND_DISPLAY:-}" && -z "${DISPLAY:-}" ]]; then
        die "No GUI session detected. DISPLAY and WAYLAND_DISPLAY are both empty."
      fi
      ;;
    Darwin)
      ;;
    *)
      info "Warning: unsupported OS $(uname -s); continuing."
      ;;
  esac
}

start_kitty() {
  require_base_tools
  desktop_check

  if socket_ready; then
    info "Kitty is already ready at $SOCKET_URI"
    export_hint
    return 0
  fi

  rm -f "$KITTY_AGENT_SOCKET"

  info "Starting dedicated Kitty instance..."
  nohup "$KITTY_BIN" \
    --listen-on "$SOCKET_URI" \
    -o allow_remote_control=yes \
    --title "$KITTY_AGENT_TITLE" \
    >"$KITTY_LOG" 2>&1 &

  echo "$!" > "$PID_FILE"

  local deadline=$((SECONDS + KITTY_AGENT_START_TIMEOUT))
  until socket_ready; do
    if (( SECONDS >= deadline )); then
      printf '\nKitty log:\n' >&2
      tail -n 80 "$KITTY_LOG" >&2 || true
      die "Kitty did not become ready within ${KITTY_AGENT_START_TIMEOUT}s"
    fi
    sleep 0.2
  done

  info "Kitty is ready."
  export_hint
}

export_hint() {
  cat <<EOF
export KITTY_LISTEN_ON='$SOCKET_URI'
EOF
}

status_kitty() {
  if socket_ready; then
    info "READY: $SOCKET_URI"
    remote ls
  else
    info "NOT READY: $SOCKET_URI"
    exit 1
  fi
}

launch_command() {
  start_kitty

  (($# > 0)) || die "run requires a command after --"

  if [[ "${1:-}" == "--" ]]; then
    shift
  fi
  (($# > 0)) || die "run requires a command after --"

  local quoted
  printf -v quoted '%q ' "$@"

  : > "$COMMAND_LOG"
  info "Launching command in Kitty: $*"

  local hold_suffix=""
  if [[ "$KITTY_AGENT_KEEP_OPEN" == "1" ]]; then
    hold_suffix='; rc=$?; printf "\n[process exited with status %s]\n" "$rc"; exec "${SHELL:-/bin/bash}"'
  fi

  remote launch \
    --type=os-window \
    --title "${KITTY_AGENT_TITLE}-run" \
    --cwd "$KITTY_AGENT_CWD" \
    --env "KITTY_LISTEN_ON=$SOCKET_URI" \
    bash -lc "
      set -o pipefail
      $quoted 2>&1 | tee '$COMMAND_LOG'
      rc=\${PIPESTATUS[0]}
      $hold_suffix
      exit \$rc
    "

  info "Command launched."
  info "Combined output log: $COMMAND_LOG"
}

launch_shell() {
  start_kitty

  remote launch \
    --type=os-window \
    --title "${KITTY_AGENT_TITLE}-shell" \
    --cwd "$KITTY_AGENT_CWD" \
    --env "KITTY_LISTEN_ON=$SOCKET_URI" \
    "${SHELL:-/bin/bash}"

  info "Interactive shell launched."
}

send_text() {
  start_kitty
  (($# > 0)) || die "send-text requires text"
  remote send-text --match "title:${KITTY_AGENT_TITLE}-*" "$*"
}

get_text() {
  start_kitty
  # Kitty remote matching does not consistently preserve the title assigned by
  # launch --type=os-window across versions. Query the dedicated instance's
  # active windows without a title filter so diagnostics remain reliable.
  remote get-text --extent=all
}

wait_for_run() {
  local seconds="${1:-1}"
  [[ "$seconds" =~ ^[0-9]+$ ]] || die "wait requires a non-negative integer seconds value"
  sleep "$seconds"
}

take_screenshot() {
  start_kitty

  local output="${1:-${KITTY_AGENT_LOG_DIR}/kitty-$(date +%Y%m%d-%H%M%S).png}"
  local os
  os="$(uname -s)"

  case "$os" in
    Linux)
      if have grim && [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        grim "$output"
      elif have gnome-screenshot; then
        gnome-screenshot -f "$output"
      elif have spectacle; then
        spectacle -b -n -o "$output"
      elif have import && [[ -n "${DISPLAY:-}" ]]; then
        import -window root "$output"
      else
        die "No supported screenshot tool found. Install grim, gnome-screenshot, spectacle, or ImageMagick."
      fi
      ;;
    Darwin)
      have screencapture || die "screencapture not found"
      screencapture -x "$output"
      ;;
    *)
      die "Screenshot is not supported on $(uname -s)"
      ;;
  esac

  info "Screenshot saved: $output"
}

stop_kitty() {
  if socket_ready; then
    info "Stopping Kitty..."
    remote close-window --match "title:${KITTY_AGENT_TITLE}-run" || true
    remote close-window --match "title:${KITTY_AGENT_TITLE}-shell" || true
  fi

  if [[ -f "$PID_FILE" ]]; then
    local pid
    pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
      kill "$pid" 2>/dev/null || true
    fi
    rm -f "$PID_FILE"
  fi

  rm -f "$KITTY_AGENT_SOCKET"
  info "Stopped."
}

doctor() {
  require_base_tools

  printf 'OS: %s\n' "$(uname -s)"
  printf 'Kitty: %s\n' "$(command -v "$KITTY_BIN")"
  printf 'Socket: %s\n' "$SOCKET_URI"
  printf 'DISPLAY: %s\n' "${DISPLAY:-<empty>}"
  printf 'WAYLAND_DISPLAY: %s\n' "${WAYLAND_DISPLAY:-<empty>}"
  printf 'XDG_RUNTIME_DIR: %s\n' "${XDG_RUNTIME_DIR:-<empty>}"

  if socket_ready; then
    printf 'Remote control: READY\n'
  else
    printf 'Remote control: NOT READY\n'
  fi

  case "$(uname -s)" in
    Linux)
      for tool in grim gnome-screenshot spectacle import; do
        if have "$tool"; then
          printf 'Screenshot tool: %s\n' "$tool"
          break
        fi
      done
      ;;
    Darwin)
      printf 'Screenshot tool: screencapture\n'
      ;;
  esac
}

usage() {
  cat <<'EOF'
Usage:
  kitty-agent.sh start
  kitty-agent.sh status
  kitty-agent.sh doctor
  kitty-agent.sh run -- <command> [args...]
  kitty-agent.sh wait [seconds]
  kitty-agent.sh shell
  kitty-agent.sh send-text <text>
  kitty-agent.sh get-text
  kitty-agent.sh screenshot [output.png]
  kitty-agent.sh stop

Typical agent workflow:
  ./scripts/kitty-agent.sh doctor
  ./scripts/kitty-agent.sh start
  ./scripts/kitty-agent.sh run -- ./target/debug/moo
  ./scripts/kitty-agent.sh wait 300
  ./scripts/kitty-agent.sh screenshot /tmp/moo-validation.png
  ./scripts/kitty-agent.sh get-text > /tmp/moo-terminal.txt
  ./scripts/kitty-agent.sh stop
EOF
}

cmd="${1:-}"
case "$cmd" in
  start)
    shift
    start_kitty "$@"
    ;;
  status)
    shift
    status_kitty "$@"
    ;;
  doctor)
    shift
    doctor "$@"
    ;;
  run)
    shift
    launch_command "$@"
    ;;
  wait)
    shift
    wait_for_run "$@"
    ;;
  shell)
    shift
    launch_shell "$@"
    ;;
  send-text)
    shift
    send_text "$@"
    ;;
  get-text)
    shift
    get_text "$@"
    ;;
  screenshot)
    shift
    take_screenshot "$@"
    ;;
  stop)
    shift
    stop_kitty "$@"
    ;;
  -h|--help|help|"")
    usage
    ;;
  *)
    usage >&2
    die "Unknown command: $cmd"
    ;;
esac
