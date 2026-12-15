#!/usr/bin/env bash
# Downloads test oracles and (optionally) tools. Safe to re-run; existing downloads are skipped.
#
#   scripts/fetch-testdata.sh                 # SingleStepTests, z80test, Fuse vectors, checks zex
#   scripts/fetch-testdata.sh --z88dk         # also download z88dk into tools/z88dk
#   scripts/fetch-testdata.sh --docs          # also download Z80 Documented PDF into docs/reference/external
#   scripts/fetch-testdata.sh --skip-sst      # skip the big SingleStepTests clone
#
# Requires: git, curl, unzip.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TD="$ROOT/testdata"
DO_Z88DK=0; DO_DOCS=0; SKIP_SST=0
for a in "$@"; do
  case "$a" in
    --z88dk) DO_Z88DK=1 ;;
    --docs) DO_DOCS=1 ;;
    --skip-sst) SKIP_SST=1 ;;
    -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
    *) echo "unknown option: $a" >&2; exit 2 ;;
  esac
done
need() { command -v "$1" >/dev/null || { echo "missing required tool: $1" >&2; exit 1; }; }
need git; need curl; need unzip
mkdir -p "$TD"

# 1. SingleStepTests/z80: per-opcode JSON tests with bus cycles. The main CPU oracle.
if [ "$SKIP_SST" -eq 0 ]; then
  if [ -d "$TD/singlesteptests/v1" ]; then
    echo "[sst] already present"
  else
    echo "[sst] cloning SingleStepTests/z80 (large, several hundred MB)..."
    git clone --depth 1 https://github.com/SingleStepTests/z80 "$TD/singlesteptests"
  fi
fi

# 2. z80test 1.2a (Patrik Rak): prebuilt .tap files in the release zip.
if [ -d "$TD/z80test" ] && ls "$TD"/z80test/*.tap >/dev/null 2>&1; then
  echo "[z80test] already present"
else
  echo "[z80test] downloading..."
  mkdir -p "$TD/z80test"
  curl -fL -o "$TD/z80test.zip" https://github.com/raxoft/z80test/releases/download/v1.2a/z80test-1.2a.zip
  unzip -q -o "$TD/z80test.zip" -d "$TD/z80test-extract"
  find "$TD/z80test-extract" -type f \( -name '*.tap' -o -name '*.txt' \) -exec cp {} "$TD/z80test/" \;
  rm -rf "$TD/z80test-extract" "$TD/z80test.zip"
fi

# 3. Fuse Z80 core test vectors.
mkdir -p "$TD/fuse"
for f in tests.in tests.expected; do
  if [ -s "$TD/fuse/$f" ]; then echo "[fuse] $f already present"; else
    echo "[fuse] downloading $f"
    curl -fL -o "$TD/fuse/$f" "https://raw.githubusercontent.com/fuse-emulator/fuse/master/z80/tests/$f"
  fi
done

# 4. zexdoc/zexall are supplied by you (not downloaded). Expected in testdata/zex/.
mkdir -p "$TD/zex"
for f in zexdoc.com zexall.com; do
  if [ -f "$TD/$f" ] && [ ! -f "$TD/zex/$f" ]; then mv "$TD/$f" "$TD/zex/$f"; echo "[zex] moved $f into testdata/zex/"; fi
  if [ -f "$TD/zex/$f" ]; then echo "[zex] $f OK"; else echo "[zex] MISSING: put $f in testdata/zex/"; fi
done

# 5. Optional: z88dk (assembler, C compiler, appmake for TAP/TZX, z88dk-ticks simulator).
if [ "$DO_Z88DK" -eq 1 ]; then
  if [ -d "$ROOT/tools/z88dk" ]; then echo "[z88dk] already present"; else
    case "$(uname -s)" in Linux*) pat='linux' ;; Darwin*) pat='osx|mac' ;; *) pat='win32|win64' ;; esac
    echo "[z88dk] querying latest release (pattern: $pat)..."
    url=$(curl -fsSL https://api.github.com/repos/z88dk/z88dk/releases/latest \
      | grep -o '"browser_download_url": *"[^"]*"' | cut -d'"' -f4 | grep -E -i "$pat" | head -1 || true)
    if [ -z "$url" ]; then
      echo "[z88dk] no matching release asset found. Download manually from https://github.com/z88dk/z88dk/releases" >&2
      echo "        or the nightly builds linked from https://z88dk.org and extract into tools/z88dk" >&2
    else
      mkdir -p "$ROOT/tools/z88dk"
      echo "[z88dk] downloading $url"
      curl -fL -o "$ROOT/tools/z88dk.archive" "$url"
      case "$url" in *.zip) unzip -q -o "$ROOT/tools/z88dk.archive" -d "$ROOT/tools/" ;; *) tar -xf "$ROOT/tools/z88dk.archive" -C "$ROOT/tools/" ;; esac
      rm -f "$ROOT/tools/z88dk.archive"
      echo "[z88dk] extracted under tools/ (set ZCCCFG and add bin/ to PATH, see docs/TESTING.md)"
    fi
  fi
fi

# 6. Optional: reference PDFs (not redistributed in the repo).
if [ "$DO_DOCS" -eq 1 ]; then
  mkdir -p "$ROOT/docs/reference/external"
  out="$ROOT/docs/reference/external/z80-documented.pdf"
  if [ -s "$out" ]; then echo "[docs] already present"; else
    curl -fL -o "$out" http://www.z80.info/zip/z80-documented.pdf \
      || curl -fL -o "$out" http://datasheets.chipdb.org/Zilog/Z80/z80-documented-0.90.pdf \
      || echo "[docs] could not download Z80 Documented; get it manually (see docs/reference/z80.md)" >&2
  fi
fi

echo "done."
