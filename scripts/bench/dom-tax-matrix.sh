#!/usr/bin/env bash
# DOM-method-tax verification matrix (memory: dom-method-call-tax).
#
# Measures the per-distinct-method Document/Window call cost against tsgo on:
#   qd0   zero-DOM baseline (fixed overhead)
#   qd20  20 distinct document/window method calls (the tax)
#   vite  real vite-vanilla row (one querySelector statement was 60% of the run)
#
# Usage: scripts/bench/dom-tax-matrix.sh [path-to-tsz-binary]
set -euo pipefail
cd "$(dirname "$0")/../.."

BIN="${1:-.target/release/tsz}"
TSGO=.target-bench/tools/tsgo/node_modules/.bin/tsgo
[ -x "$TSGO" ] || TSGO=.target-bench/tools/tsgo/node_modules/@typescript/native-preview-darwin-arm64/lib/tsgo
VITE=.target-bench/external/vite-vanilla-ts-live/tsconfig.json

mkproj() { # name, source
  local d="/tmp/domtax_$1"
  mkdir -p "$d"
  printf '{"compilerOptions":{"strict":true,"lib":["es2020","dom"],"noEmit":true},"files":["main.ts"]}' >"$d/tsconfig.json"
  printf '%s\n' "$2" >"$d/main.ts"
  echo "$d/tsconfig.json"
}

QD0=$(mkproj qd0 'const x: number = 1;')
QD20=$(mkproj qd20 'const a = document.getElementById("a");
const b = document.querySelector("#b");
const c = document.querySelectorAll(".c");
document.addEventListener("click", () => {});
const e = document.createElement("div");
const t = document.createTextNode("t");
const f = document.getElementsByClassName("f");
const g = document.getElementsByTagName("div");
document.append("x");
document.prepend("y");
const h = document.importNode(e);
const i = document.adoptNode(e);
const j = document.hasFocus();
const k = document.getSelection();
document.replaceChildren();
const l = document.contains(e);
window.alert("hi");
const m = window.getComputedStyle(e);
window.addEventListener("resize", () => {});
const n = window.matchMedia("(min-width: 0px)");')

best_of() { # bin, cfg -> min wall seconds of 5
  local bin="$1" cfg="$2" best=9 t
  "$bin" --noEmit -p "$cfg" >/dev/null 2>&1 || true # warm
  for _ in 1 2 3 4 5; do
    t=$({ /usr/bin/time -p sh -c "$bin --noEmit -p $cfg >/dev/null 2>&1"; } 2>&1 | awk '/real/{print $2}')
    best=$(awk -v a="$best" -v b="$t" 'BEGIN{print (b<a)?b:a}')
  done
  echo "$best"
}

errs() { "$1" --noEmit -p "$2" 2>&1 | grep -c "error TS" || true; }

printf '%-6s %-12s %-12s %-10s\n' row tsz tsgo "tsz errs"
for row in "qd0:$QD0" "qd20:$QD20" "vite:$VITE"; do
  name="${row%%:*}"; cfg="${row#*:}"
  [ -f "$cfg" ] || { printf '%-6s missing\n' "$name"; continue; }
  printf '%-6s %-12s %-12s %-10s\n' "$name" "$(best_of "$BIN" "$cfg")s" "$(best_of "$TSGO" "$cfg")s" "$(errs "$BIN" "$cfg")"
done
