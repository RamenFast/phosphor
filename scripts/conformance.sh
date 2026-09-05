#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The standard, executable — every clause of
# ~/Dev/ClaudeWorkspace/AGENT-CLI-STANDARD.md as an independent numbered
# check against a real binary. No claim is remembered; each one is run.
#
#   scripts/conformance.sh [path-to-phosphor] [--json]
#
# Prints a ledger on a TTY, one envelope when piped or --json.
# Exit: 0 all pass · 3 bad arguments · 4 one or more failed.
#
# Isolation: a private absent PHOSPHOR_CTL_SOCKET pins every client, so
# no runtime or /tmp fallback can reach the scope Ben has open. This suite never starts a GUI.
#
# The spine is the same shape sysmon and sudoplz use. Vendored on
# purpose rather than shared: a repo should never break because a
# library moved.
set -uo pipefail

tool="phosphor-conformance"
bin="${1:-target/release/phosphor}"
[ "${bin}" = "--json" ] && { bin="target/release/phosphor"; force_json=1; }
force_json="${force_json:-0}"
[ "${2:-}" = "--json" ] && force_json=1

if [ -x "${bin}" ]; then
  bin="$(realpath "${bin}")"
elif command -v "${bin}" >/dev/null 2>&1; then
  bin="$(command -v "${bin}")"
else
  printf '%s\n' "conformance: no runnable binary at '${bin}'" >&2
  printf '%s\n' "fix: cargo build --release -p phosphor-app, or pass a path" >&2
  exit 3
fi

command -v jq >/dev/null 2>&1 || {
  printf '%s\n' "conformance: jq is required" >&2
  printf '%s\n' "fix: sudo apt install jq" >&2
  exit 3
}

run_root="$(mktemp -d /tmp/phosphor-conformance.XXXXXX)"
export XDG_RUNTIME_DIR="${run_root}/run"
export PHOSPHOR_CTL_SOCKET="${run_root}/absent.sock"
export XDG_CONFIG_HOME="${run_root}/config"
export PHOSPHOR_NO_SINGLE_INSTANCE=1
export DISPLAY="${run_root}/absent-display"
unset WAYLAND_DISPLAY WAYLAND_SOCKET
mkdir -p "${XDG_RUNTIME_DIR}"
chmod 700 "${XDG_RUNTIME_DIR}"
cleanup() { rm -rf "${run_root}"; }
trap cleanup EXIT

passed=0
failed=0
results_json="[]"

record() { # id clause verdict note
  local id="$1" clause="$2" verdict="$3" note="$4"
  if [ "${verdict}" = "pass" ]; then
    passed=$((passed + 1))
    [ "${force_json}" = "0" ] && [ -t 1 ] && printf '\033[32m  ✓ %-4s %s\033[0m\n' "${id}" "${clause}"
  else
    failed=$((failed + 1))
    [ "${force_json}" = "0" ] && [ -t 1 ] && printf '\033[31m  ✗ %-4s %s — %s\033[0m\n' "${id}" "${clause}" "${note}"
  fi
  results_json="$(jq -c --arg id "${id}" --arg clause "${clause}" \
                       --arg verdict "${verdict}" --arg note "${note}" \
                    '. + [{id: $id, clause: $clause, verdict: $verdict, note: $note}]' \
                    <<<"${results_json}")"
}

check() { # id clause fn
  local id="$1" clause="$2"; shift 2
  local note
  if note="$("$@" 2>&1)"; then
    record "${id}" "${clause}" pass "${note}"
  else
    record "${id}" "${clause}" fail "${note:-check failed}"
  fi
}

on_tty() { script -qec "$*" /dev/null 2>/dev/null; }

expect_exit() { # want -- command...
  local want="$1"; shift
  timeout --kill-after=2s 15s "$@" >/dev/null 2>&1
  local got=$?
  [ "${got}" = "${want}" ] || { printf 'wanted %s got %s from: %s' "${want}" "${got}" "$*"; return 1; }
}

# ── C1 · envelope on every one-shot (R5 covers `schema` too) ─────────
c1() {
  local bad=""
  for verb in "probe --json" "schema"; do
    local out
    out="$(${bin} ${verb} 2>/dev/null)"
    for field in status tool version ts; do
      jq -e --arg f "${field}" 'has($f)' >/dev/null 2>&1 <<<"${out}" \
        || bad="${bad} [${verb}:${field}]"
    done
    [ "$(jq -r '.tool // ""' <<<"${out}" 2>/dev/null)" = "phosphor" ] \
      || bad="${bad} [${verb}:tool]"
  done
  [ -z "${bad}" ] || { printf 'missing:%s' "${bad}"; return 1; }
  printf 'probe and schema both carry status/tool/version/ts'
}

# ── C2 · ts is ISO-8601 with a UTC offset (ruling R1) ────────────────
c2() {
  local ts
  ts="$(${bin} probe --json 2>/dev/null | jq -r '.ts // ""')"
  case "${ts}" in
    ????-??-??T??:??:??*[+-][0-9][0-9]:[0-9][0-9]|????-??-??T??:??:??*Z)
      printf 'ts=%s' "${ts}" ;;
    "") printf 'no ts field'; return 1 ;;
    *)  printf 'ts=%s is not ISO-8601 with an offset (R1)' "${ts}"; return 1 ;;
  esac
}

# ── C3 · the version is real everywhere (R2) ─────────────────────────
c3() {
  local reported manifest
  reported="$(${bin} --version 2>/dev/null | awk '{print $2}')"
  manifest="$(grep -m1 '^version' Cargo.toml 2>/dev/null | sed 's/.*"\(.*\)"/\1/')"
  [ -n "${reported}" ] || { printf '--version prints nothing'; return 1; }
  [ -n "${manifest}" ] || { printf 'no version in Cargo.toml (run from the repo root)'; return 1; }
  [ "${reported}" = "${manifest}" ] \
    || { printf '--version=%s but Cargo.toml=%s' "${reported}" "${manifest}"; return 1; }
  [ "$(${bin} schema 2>/dev/null | jq -r .version)" = "${reported}" ] \
    || { printf 'schema version != %s' "${reported}"; return 1; }
  printf 'version %s agrees across --version, Cargo.toml and the schema' "${reported}"
}

# ── C4 · every error carries an actionable fix ───────────────────────
c4() {
  local bad=""
  for provocation in "ctl" "ctl nonsuchverb" "kit validate /nonexistent.phoskit" "kit" "render" "bench --seconds 0" "probe --nonsuchflag" "tap --socket"; do
    local out fix
    out="$(${bin} ${provocation} 2>/dev/null)"
    fix="$(jq -r '.fix // ""' <<<"${out}" 2>/dev/null)"
    [ -n "${fix}" ] || bad="${bad} [${provocation}]"
  done
  [ -z "${bad}" ] || { printf 'errors without a fix:%s' "${bad}"; return 1; }
  printf 'every provoked error carries a fix'
}

# ── C5 · exit codes 0/2/3/4, each provoked ───────────────────────────
c5() {
  local bad=""
  expect_exit 0 ${bin} schema                        >/dev/null || bad="${bad} [schema]"
  expect_exit 0 ${bin} probe --json                  >/dev/null || bad="${bad} [probe]"
  expect_exit 0 ${bin} --version                     >/dev/null || bad="${bad} [version]"
  expect_exit 3 ${bin} nonsuchverb                   >/dev/null || bad="${bad} [bad-verb]"
  expect_exit 3 ${bin} --nonsuchflag                 >/dev/null || bad="${bad} [bad-flag]"
  expect_exit 3 ${bin} ctl                           >/dev/null || bad="${bad} [ctl-bare]"
  expect_exit 3 ${bin} kit validate /nonexistent.phoskit >/dev/null || bad="${bad} [kit-missing-file]"
  expect_exit 3 ${bin} render                       >/dev/null || bad="${bad} [render-bare]"
  expect_exit 3 ${bin} bench --seconds 0            >/dev/null || bad="${bad} [bench-zero]"
  expect_exit 3 ${bin} probe --nonsuchflag           >/dev/null || bad="${bad} [probe-bad-flag]"
  expect_exit 3 ${bin} tap --frames 1                >/dev/null || bad="${bad} [tap-unsupported-frames]"
  # `tap` with nothing running is the standard's unavailable case
  expect_exit 2 ${bin} tap                >/dev/null || bad="${bad} [tap-while-down]"
  printf 'not audio\n' >"${run_root}/invalid.wav"
  expect_exit 4 ${bin} render "${run_root}/invalid.wav" "${run_root}/invalid.mp4" \
    --renderer cpu --size 32x32 --rate 48000 >/dev/null || bad="${bad} [render-runtime]"
  [ -z "${bad}" ] || { printf 'exit-code drift:%s' "${bad}"; return 1; }
  printf '0 ok · 2 unavailable · 3 bad args · 4 runtime failure all provoked and correct'
}

# ── C5b · a typo must never reach the GUI ────────────────────────────
# `phosphor nonsuchverb` used to fall through to the FILE path: on a
# desktop that raises a scope window (a focus steal on Ben's screen);
# headless it dies inside winit and exits 0. An agent's typo is not a
# request to open a window. BUGLOG #12.
c5b() {
  local bad="" out code
  out="$(${bin} nonsuchverb 2>&1)"; code=$?
  [ "${code}" = "3" ] || bad="${bad} [exit-${code}]"
  grep -qi "unknown command" <<<"${out}" || bad="${bad} [does-not-say-unknown-command]"
  grep -qi "usage:" <<<"${out}" || bad="${bad} [shows-no-usage]"
  grep -qi "winit\|event loop\|WAYLAND_DISPLAY" <<<"${out}" \
    && bad="${bad} [reached-the-GUI-path]"
  # but a real file must still be treated as a file, not a typo
  local probe_file="${run_root}/exists.wav"
  : >"${probe_file}"
  # A bad option stops before window creation. Its error proves that the
  # existing file reached the GUI argument parser, not the unknown-verb branch.
  out="$(timeout --kill-after=2s 15s "${bin}" "${probe_file}" --nonsuchflag 2>&1)"; code=$?
  [ "${code}" = "3" ] || bad="${bad} [existing-file-exit-${code}]"
  grep -qi "unknown option" <<<"${out}" || bad="${bad} [existing-file-rejected-as-typo]"
  [ -z "${bad}" ] || { printf 'typo handling:%s' "${bad}"; return 1; }
  printf 'a typo exits 3 with usage and never reaches the window'
}

# ── C6 · isatty auto-switch, both directions ─────────────────────────
c6() {
  local piped tty_out bad=""
  piped="$(${bin} probe 2>/dev/null)"
  jq -e . >/dev/null 2>&1 <<<"${piped}" || bad="${bad} [piped-not-json]"
  tty_out="$(on_tty "${bin} probe")"
  jq -e . >/dev/null 2>&1 <<<"${tty_out}" && bad="${bad} [tty-emitted-json]"
  [ -z "${bad}" ] || { printf 'auto-switch:%s' "${bad}"; return 1; }
  printf 'pipe → envelope, tty → prose'
}

# ── C7 · --json forces the envelope on a tty ─────────────────────────
c7() {
  local out
  out="$(on_tty "${bin} probe --json")"
  jq -e 'has("status")' >/dev/null 2>&1 <<<"${out}" \
    || { printf '%s' '--json did not force an envelope on a terminal'; return 1; }
  printf '%s' '--json forces the envelope on a terminal'
}

# ── C8 · schema is strict, complete, and matches the binary ──────────
c8() {
  local schema bad=""
  schema="$(${bin} schema 2>/dev/null)"
  jq -e . >/dev/null 2>&1 <<<"${schema}" || { printf 'schema is not JSON'; return 1; }
  grep -q 'additionalProperties' <<<"${schema}" || bad="${bad} [not-strict]"
  jq -e '.enums.exit_codes' >/dev/null 2>&1 <<<"${schema}" || bad="${bad} [no-exit-codes]"

  # every verb `--help` advertises must be in the schema. bench and
  # render were in the binary and the help but absent from the schema
  # for four releases — the hole the standard poked at this tool.
  local helped
  helped="$(${bin} --help 2>&1 | grep -oE '^\x20*phosphor [a-z]+' | awk '{print $2}' | sort -u)"
  for verb in ${helped}; do
    jq -e --arg v "${verb}" '.verbs | has($v)' >/dev/null 2>&1 <<<"${schema}" \
      || bad="${bad} [help-has-${verb}-schema-does-not]"
  done
  # and the structured emitters publish their shape
  for verb in probe ctl bench render; do
    jq -e --arg v "${verb}" '.outputs | has($v)' >/dev/null 2>&1 <<<"${schema}" \
      || bad="${bad} [${verb}-publishes-no-output-shape]"
  done
  [ -z "${bad}" ] || { printf 'schema gaps:%s' "${bad}"; return 1; }
  printf 'schema is strict and names every verb the help advertises'
}

# ── C9 · piped stdout is pure JSON ───────────────────────────────────
c9() {
  local bad=""
  for verb in "probe" "schema"; do
    local out
    out="$(${bin} ${verb} 2>/dev/null)"
    jq -e . >/dev/null 2>&1 <<<"${out}" || bad="${bad} [${verb}]"
  done
  [ -z "${bad}" ] || { printf 'stdout not pure JSON for:%s' "${bad}"; return 1; }
  printf 'piped one-shots parse whole'
}

# ── C10 · hostile input never panics or leaves the exit set ──────────
c10() {
  local bad=""
  local hostile=(
    "ctl seek abc" "ctl volume 99" "ctl volume -1" "ctl gain NaN"
    "ctl mode nonsuch" "ctl theme nonsuch" "kit inspect /dev/null"
    "probe --json --json" "🚫" "tap --frames abc"
  )
  for attack in "${hostile[@]}"; do
    local stderr_file code
    stderr_file="${run_root}/attack.err"
    timeout 25 ${bin} ${attack} >/dev/null 2>"${stderr_file}"
    code=$?
    case "${code}" in
      0|2|3|4) ;;
      *) bad="${bad} [${attack}:exit-${code}]" ;;
    esac
    grep -qi "panicked at\|RUST_BACKTRACE\|stack backtrace" "${stderr_file}" \
      && bad="${bad} [${attack}:PANIC]"
  done
  [ -z "${bad}" ] || { printf 'hostile input escaped the contract:%s' "${bad}"; return 1; }
  printf 'all %d hostile inputs stayed inside 0/2/3/4 with no panic' "${#hostile[@]}"
}

# ── C11 · language law: Rust, and no GTK (AGENTS.md §3) ──────────────
c11() {
  local bad=""
  local python_files gtk_crates
  python_files="$(git ls-files '*.py' 2>/dev/null | head -n 3)"
  [ -z "${python_files}" ] || bad="${bad} [python:${python_files//$'\n'/,}]"
  gtk_crates="$(grep -iE '^name = "(gtk|gdk|glib|gobject|atk|pango|libadwaita)' Cargo.lock 2>/dev/null | head -n 3)"
  [ -z "${gtk_crates}" ] || bad="${bad} [gtk:${gtk_crates//$'\n'/,}]"
  [ -z "${bad}" ] || { printf 'language law violated:%s' "${bad}"; return 1; }
  printf 'no .py files and no gtk/gdk/glib crates in the lock tree'
}

# ── C12 · if it compiles, it installs (AGENTS.md §3) ─────────────────
c12() {
  local bad=""
  command -v phosphor >/dev/null 2>&1 || bad="${bad} [not-on-PATH]"
  [ -f /usr/share/applications/phosphor.desktop ] \
    || [ -f "${HOME}/.local/share/applications/phosphor.desktop" ] \
    || bad="${bad} [no-.desktop]"
  man -w phosphor >/dev/null 2>&1 || bad="${bad} [no-man-page]"
  [ -z "${bad}" ] || { printf 'native install incomplete:%s' "${bad}"; return 1; }
  printf 'PATH binary + .desktop + man page all present'
}

# ── run ──────────────────────────────────────────────────────────────
if [ "${force_json}" = "0" ] && [ -t 1 ]; then
  printf '\033[36m» conformance · %s\033[0m\n' "${bin}"
fi

check C1  "envelope on every one-shot, schema included (R5)"    c1
check C2  "ts is ISO-8601 with a UTC offset (R1)"               c2
check C3  "the version is real everywhere (R2)"                 c3
check C4  "every error carries an actionable fix"               c4
check C5  "exit codes 0/2/3/4 provoked and correct (R4)"        c5
check C5b "a typo exits 3 and never reaches the GUI"            c5b
check C6  "isatty auto-switch, both directions"                 c6
check C7  "--json forces the envelope on a tty"                 c7
check C8  "schema is strict and matches the binary"             c8
check C9  "piped stdout is pure JSON"                           c9
check C10 "hostile input never panics or leaves 0/2/3/4"        c10
check C11 "language law: Rust, no GTK"                          c11
check C12 "if it compiles, it installs"                         c12

total=$((passed + failed))
status="ok"; exit_code=0
[ "${failed}" -gt 0 ] && { status="error"; exit_code=4; }

if [ "${force_json}" = "1" ] || [ ! -t 1 ]; then
  jq -n -c \
    --arg status "${status}" --arg tool "${tool}" \
    --arg version "$(${bin} --version 2>/dev/null | awk '{print $2}')" \
    --arg ts "$(date --iso-8601=seconds)" \
    --arg binary "${bin}" \
    --argjson passed "${passed}" --argjson failed "${failed}" --argjson total "${total}" \
    --argjson checks "${results_json}" \
    --arg error "${failed} of ${total} conformance checks failed" \
    --arg fix "read .result.checks[] | select(.verdict==\"fail\") for the clause and what to change" \
    'if $status == "ok"
     then {status:$status, tool:$tool, version:$version, ts:$ts,
           result:{binary:$binary, passed:$passed, failed:$failed, total:$total, checks:$checks}}
     else {status:$status, tool:$tool, version:$version, ts:$ts, error:$error, fix:$fix,
           result:{binary:$binary, passed:$passed, failed:$failed, total:$total, checks:$checks}}
     end'
else
  printf '\n'
  if [ "${failed}" = "0" ]; then
    printf '\033[32m%d/%d — conformant.\033[0m\n' "${passed}" "${total}"
  else
    printf '\033[31m%d/%d passed · %d to go.\033[0m\n' "${passed}" "${total}" "${failed}"
  fi
fi

exit "${exit_code}"
