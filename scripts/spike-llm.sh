#!/usr/bin/env bash
# spike-llm.sh — Phase 0 spike of the local advisor (PRD §6), macOS / Linux.
#
# What it does, in order:
#   1. Picks the pinned llama.cpp build for this OS/CPU and the pinned
#      Qwen3.5-4B Q4_K_M model, prints their sizes and asks for confirmation.
#   2. Downloads them into a cache folder OUTSIDE the repo and checks their
#      SHA-256 (a mismatch stops the script).
#   3. Starts `llama-server` on 127.0.0.1 only, with --jinja (tool calling)
#      and reasoning turned off (Qwen3.5 "thinking" mode).
#   4. Runs the ignored live tests of the advisor crate against it:
#        cargo test -p brickstreet-advisor -- --ignored live_
#   5. Stops the server when the script exits.
#
# Usage:  scripts/spike-llm.sh [--yes]
#   --yes                       skip the confirmation prompt
# Environment:
#   BRICKSTREET_SPIKE_DIR       cache folder (default: ~/.cache/brickstreet-spike)
#   BRICKSTREET_LLM_PORT        port of llama-server (default: 9931)
#   BRICKSTREET_LLAMA_VARIANT   Linux x64 only: "cpu" (default) or "vulkan"
#
# Pins (checked on 2026-12-20 with the GitHub and Hugging Face APIs):
#   - llama.cpp build b13368 = the build behind release v1.2.0 (2026-12-16).
#     Asset names and SHA-256 come from the GitHub release "digest" field.
#   - unsloth/Qwen3.5-4B-GGUF, commit e87f176479d0855a907a41277aca2f8ee7a09523,
#     file Qwen3.5-4B-Q4_K_M.gguf, licence Apache-2.0. Size and SHA-256 come
#     from the Hugging Face LFS metadata.
#   [UNVERIFIED] the folder layout inside the llama.cpp archives: we search for
#   the `llama-server` binary instead of assuming a path.
#   [UNVERIFIED] Intel Macs: llama.cpp publishes no macOS x64 build (PRD §6
#   open question), so the script stops there.

set -euo pipefail

# ---------------------------------------------------------------- pins ------
LLAMA_BUILD="b13368"
LLAMA_BASE_URL="https://github.com/ggml-org/llama.cpp/releases/download/${LLAMA_BUILD}"

MODEL_REPO="unsloth/Qwen3.5-4B-GGUF"
MODEL_REVISION="e87f176479d0855a907a41277aca2f8ee7a09523"
MODEL_FILE="Qwen3.5-4B-Q4_K_M.gguf"
MODEL_SIZE=2740937888
MODEL_SHA256="00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4"
MODEL_URL="https://huggingface.co/${MODEL_REPO}/resolve/${MODEL_REVISION}/${MODEL_FILE}"

# ------------------------------------------------------------- settings -----
ASSUME_YES="no"
if [[ "${1:-}" == "--yes" ]]; then ASSUME_YES="yes"; fi

SPIKE_DIR="${BRICKSTREET_SPIKE_DIR:-$HOME/.cache/brickstreet-spike}"
PORT="${BRICKSTREET_LLM_PORT:-9931}"
VARIANT="${BRICKSTREET_LLAMA_VARIANT:-cpu}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

die() { echo "error: $*" >&2; exit 1; }

# --------------------------------------------- pick the llama.cpp asset -----
OS="$(uname -s)"
ARCH="$(uname -m)"
case "${OS}/${ARCH}" in
  Darwin/arm64)
    LLAMA_ASSET="llama-${LLAMA_BUILD}-bin-macos-arm64.tar.gz"
    LLAMA_SIZE=17629551
    LLAMA_SHA256="615d610946ca893197d29d6fe4fced29db4a65aafc06c6883617902cdf8b066c" ;;
  Darwin/x86_64)
    die "no prebuilt llama.cpp for Intel Macs (see PRD §6). Build llama.cpp from source, start llama-server yourself, then run: BRICKSTREET_LLM_URL=http://127.0.0.1:${PORT} cargo test -p brickstreet-advisor -- --ignored live_ --nocapture --test-threads=1" ;;
  Linux/x86_64)
    if [[ "${VARIANT}" == "vulkan" ]]; then
      LLAMA_ASSET="llama-${LLAMA_BUILD}-bin-ubuntu-vulkan-x64.tar.gz"
      LLAMA_SIZE=29003767
      LLAMA_SHA256="cf3808175fe69d93f2b5283a9585638603cb61a7b4e6bb7e03fc2f8994ebddd5"
    else
      LLAMA_ASSET="llama-${LLAMA_BUILD}-bin-ubuntu-x64.tar.gz"
      LLAMA_SIZE=24501903
      LLAMA_SHA256="20bc773e5520fd593df1cd7f51d9845f4b7e565296fbda940db739727358ba83"
    fi ;;
  Linux/aarch64|Linux/arm64)
    LLAMA_ASSET="llama-${LLAMA_BUILD}-bin-ubuntu-arm64.tar.gz"
    LLAMA_SIZE=19904357
    LLAMA_SHA256="d8d87879ea308f4f3e6bfcd2ed2b913e39da20d1da890958607be6aa51494580" ;;
  *)
    die "unsupported platform ${OS}/${ARCH}" ;;
esac
LLAMA_URL="${LLAMA_BASE_URL}/${LLAMA_ASSET}"

# --------------------------------------------------------------- helpers ----
human_size() { awk -v b="$1" 'BEGIN { printf "%.1f MB", b / 1000000 }'; }

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

# Downloads $1 to $2 unless a file with the right hash is already there.
download_verified() {
  local url="$1" dest="$2" expected="$3"
  if [[ -f "${dest}" ]] && [[ "$(sha256_of "${dest}")" == "${expected}" ]]; then
    echo "  already downloaded: ${dest}"
    return
  fi
  echo "  downloading ${url}"
  curl --fail --location --proto '=https' --tlsv1.2 --continue-at - \
       --output "${dest}.part" "${url}"
  local actual
  actual="$(sha256_of "${dest}.part")"
  if [[ "${actual}" != "${expected}" ]]; then
    rm -f "${dest}.part"
    die "SHA-256 mismatch for ${dest}: expected ${expected}, got ${actual}"
  fi
  mv "${dest}.part" "${dest}"
  echo "  SHA-256 OK"
}

# ------------------------------------------------------------ confirm -------
echo "BrickStreet advisor spike"
echo "  llama.cpp ${LLAMA_BUILD}: ${LLAMA_ASSET} ($(human_size "${LLAMA_SIZE}"))"
echo "  model: ${MODEL_REPO} ${MODEL_FILE} ($(human_size "${MODEL_SIZE}"))"
echo "  cache folder: ${SPIKE_DIR}"
echo "  server: http://127.0.0.1:${PORT} (loopback only)"
if [[ "${ASSUME_YES}" != "yes" ]]; then
  read -r -p "Download (if needed) and run? [y/N] " answer
  [[ "${answer}" =~ ^[yY]$ ]] || { echo "Cancelled."; exit 0; }
fi

# ----------------------------------------------------------- download -------
mkdir -p "${SPIKE_DIR}/downloads" "${SPIKE_DIR}/models"
download_verified "${LLAMA_URL}" "${SPIKE_DIR}/downloads/${LLAMA_ASSET}" "${LLAMA_SHA256}"
download_verified "${MODEL_URL}" "${SPIKE_DIR}/models/${MODEL_FILE}" "${MODEL_SHA256}"

# Each build is extracted in its own empty folder.
LLAMA_DIR="${SPIKE_DIR}/llama-${LLAMA_BUILD}-${OS}-${ARCH}-${VARIANT}"
if [[ ! -d "${LLAMA_DIR}" ]]; then
  mkdir -p "${LLAMA_DIR}"
  tar -xzf "${SPIKE_DIR}/downloads/${LLAMA_ASSET}" -C "${LLAMA_DIR}"
fi
SERVER_BIN="$(find "${LLAMA_DIR}" -type f -name llama-server | head -n 1)"
[[ -n "${SERVER_BIN}" ]] || die "llama-server not found in ${LLAMA_DIR}"
chmod +x "${SERVER_BIN}"
BIN_DIR="$(dirname "${SERVER_BIN}")"

# ------------------------------------------------------------- server -------
LOG_FILE="${SPIKE_DIR}/llama-server.log"
echo "Starting llama-server (log: ${LOG_FILE})"
# The shared libraries ship next to the binary.
LD_LIBRARY_PATH="${BIN_DIR}:${LD_LIBRARY_PATH:-}" \
DYLD_LIBRARY_PATH="${BIN_DIR}:${DYLD_LIBRARY_PATH:-}" \
"${SERVER_BIN}" \
  --model "${SPIKE_DIR}/models/${MODEL_FILE}" \
  --host 127.0.0.1 \
  --port "${PORT}" \
  --jinja \
  --reasoning off \
  --ctx-size 8192 \
  >"${LOG_FILE}" 2>&1 &
SERVER_PID=$!
trap 'echo "Stopping llama-server"; kill "${SERVER_PID}" 2>/dev/null || true' EXIT

echo -n "Waiting for the model to load"
for _ in $(seq 1 180); do
  if curl --silent --fail "http://127.0.0.1:${PORT}/health" >/dev/null 2>&1; then
    echo " ready."
    break
  fi
  if ! kill -0 "${SERVER_PID}" 2>/dev/null; then
    echo
    tail -n 30 "${LOG_FILE}" >&2
    die "llama-server stopped, see ${LOG_FILE}"
  fi
  echo -n "."
  sleep 1
done
curl --silent --fail "http://127.0.0.1:${PORT}/health" >/dev/null || die "llama-server did not become ready in 3 minutes"

# -------------------------------------------------------------- tests -------
cd "${REPO_ROOT}"
BRICKSTREET_LLM_URL="http://127.0.0.1:${PORT}" \
  cargo test -p brickstreet-advisor --test live -- --ignored live_ --nocapture --test-threads=1
