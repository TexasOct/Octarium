#!/usr/bin/env bash
# Batch dispatch of pi agents: one agent per page plan, all in parallel.
#
#   dispatch.sh list                 plans and their wave
#   dispatch.sh start [page...]      start pages (default: every wave-1 page)
#   dispatch.sh start --wave 2       start a wave; wave 2 waits for wave 1
#   dispatch.sh status               running / exit code / report per page
#   dispatch.sh logs <page>          follow one agent's log
#   dispatch.sh stop [page...]       stop agents (default: every running one)
#
# A page is a plan file `<page>.md` beside this script (README.md is the
# shared rules, not a page). Its first line `<!-- wave: N -->` names its wave
# (default 1). Add a plan file to add a page. FORCE=1 starts a later wave
# even while an earlier one is still running.
#
# Environment:
#   PI_BIN    pi executable                       (default: pi)
#   PI_ARGS   model flags, check with `pi --help` (default below)
#   DRY_RUN=1 print the commands instead of starting anything
#
# Logs, PIDs and exit codes live in target/pi-dispatch/ (ignored by Git);
# each agent writes its report to reports/<page>.md here.
# Written for macOS /bin/bash 3.2: no associative arrays or mapfile.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
cd "$root"
dir=docs/plans/11-06-nsh-ui-migration/dispatch
runs=target/pi-dispatch
mkdir -p "$runs" "$dir/reports"

PI_BIN=${PI_BIN:-pi}
PI_ARGS=${PI_ARGS:---provider magpie --model gpt-6.1-sol --thinking high}

usage() {
    sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'
    exit "${1:-0}"
}

all_pages() {
    local plan
    for plan in "$dir"/*.md; do
        plan=$(basename "$plan" .md)
        [ "$plan" = README ] || echo "$plan"
    done
}

wave_of() {
    local wave
    wave=$(head -n 1 "$dir/$1.md" | sed -n 's/^<!-- *wave: *\([0-9][0-9]*\) *-->.*/\1/p')
    echo "${wave:-1}"
}

wave_pages() {
    local page
    for page in $(all_pages); do
        [ "$(wave_of "$page")" = "$1" ] && echo "$page"
    done
    return 0
}

# Pages of a wave lower than $1 that are still running.
earlier_running() {
    local page
    for page in $(all_pages); do
        if [ "$(wave_of "$page")" -lt "$1" ] && running "$page"; then
            echo "$page"
        fi
    done
    return 0
}

running() {
    local pid_file="$runs/$1.pid"
    [ -f "$pid_file" ] && kill -0 "$(cat "$pid_file")" 2>/dev/null
}

start_page() {
    local page=$1 plan="$dir/$1.md" prompt
    if [ ! -f "$plan" ]; then
        echo "$page: no plan at $plan" >&2
        return 1
    fi
    if running "$page"; then
        echo "$page: already running (pid $(cat "$runs/$page.pid")), skipped"
        return 0
    fi
    prompt="You are the '$page' page agent in this repository ($root). Read $dir/README.md, then $plan, and carry out the plan exactly, obeying every ownership rule in README.md. Other page agents edit this working tree at the same time; touch only the files your plan owns. When done, write your report to $dir/reports/$page.md."
    # Word-split PI_ARGS into flags on purpose.
    # shellcheck disable=SC2206
    local args=($PI_ARGS)
    if [ "${DRY_RUN:-0}" = 1 ]; then
        printf '%s:' "$page"
        printf ' %q' "$PI_BIN" "${args[@]}" -p "$prompt"
        echo
        return 0
    fi
    rm -f "$runs/$page.exit"
    # The wrapper records pi's exit code so `status` can report it later.
    EXIT_FILE="$runs/$page.exit" nohup bash -c '"$@"; echo $? >"$EXIT_FILE"' _ \
        "$PI_BIN" "${args[@]}" -p "$prompt" >"$runs/$page.log" 2>&1 &
    echo $! >"$runs/$page.pid"
    echo "$page: started pid $! · log $runs/$page.log"
}

stop_page() {
    local page=$1 pid
    if ! running "$page"; then
        echo "$page: not running"
        return 0
    fi
    pid=$(cat "$runs/$page.pid")
    # Stop pi (the wrapper's child) first, then the wrapper.
    pkill -TERM -P "$pid" 2>/dev/null || true
    kill -TERM "$pid" 2>/dev/null || true
    echo "$page: stopped (pid $pid)"
}

status_page() {
    local page=$1 state report=-
    if running "$page"; then
        state="running (pid $(cat "$runs/$page.pid"))"
    elif [ -f "$runs/$page.exit" ]; then
        state="exited $(cat "$runs/$page.exit")"
    elif [ -f "$runs/$page.pid" ]; then
        state="stopped"
    else
        state="not started"
    fi
    [ -f "$dir/reports/$page.md" ] && report="$dir/reports/$page.md"
    printf '%-13s %-5s %-24s %s\n' "$page" "$(wave_of "$page")" "$state" "$report"
}

command=${1:-}
[ $# -gt 0 ] && shift
case "$command" in
list)
    for page in $(all_pages); do
        printf '%-13s wave %s\n' "$page" "$(wave_of "$page")"
    done
    ;;
start)
    if [ "${DRY_RUN:-0}" != 1 ] && ! command -v "$PI_BIN" >/dev/null; then
        echo "'$PI_BIN' not found; set PI_BIN" >&2
        exit 1
    fi
    wave=1
    if [ "${1:-}" = --wave ]; then
        [ $# -ge 2 ] || usage 1
        wave=$2
        shift 2
    fi
    pages=("$@")
    [ ${#pages[@]} -gt 0 ] || pages=($(wave_pages "$wave"))
    if [ ${#pages[@]} -eq 0 ]; then
        echo "no pages in wave $wave" >&2
        exit 1
    fi
    # A later-wave page must not race the pages it integrates.
    highest=1
    for page in "${pages[@]}"; do
        [ -f "$dir/$page.md" ] || continue
        [ "$(wave_of "$page")" -gt "$highest" ] && highest=$(wave_of "$page")
    done
    blocking=$(earlier_running "$highest")
    if [ -n "$blocking" ] && [ "${FORCE:-0}" != 1 ] && [ "${DRY_RUN:-0}" != 1 ]; then
        echo "wave $highest waits for these running pages:" $blocking >&2
        echo "check '$0 status', or set FORCE=1" >&2
        exit 1
    fi
    failed=0
    for page in "${pages[@]}"; do
        start_page "$page" || failed=1
    done
    [ "${DRY_RUN:-0}" = 1 ] || echo "follow progress with: $0 status"
    exit "$failed"
    ;;
status)
    printf '%-13s %-5s %-24s %s\n' PAGE WAVE STATE REPORT
    for page in $(all_pages); do
        status_page "$page"
    done
    ;;
logs)
    [ $# -eq 1 ] || usage 1
    [ -f "$runs/$1.log" ] || { echo "$1: no log yet" >&2; exit 1; }
    tail -n 50 -f "$runs/$1.log"
    ;;
stop)
    pages=("$@")
    [ ${#pages[@]} -gt 0 ] || pages=($(all_pages))
    for page in "${pages[@]}"; do
        stop_page "$page"
    done
    ;;
-h | --help | help | "")
    usage 0
    ;;
*)
    echo "unknown command: $command" >&2
    usage 1
    ;;
esac
