#!/usr/bin/env sh
# Cross-compiles wirepulse-agent.exe for 64-bit Windows from Linux, without the Npcap SDK:
# it builds a delay-load import library for wpcap.dll from windows/wpcap.def.
# Needs: rustup target add x86_64-pc-windows-gnu; sudo apt install gcc-mingw-w64-x86-64
set -e
cd "$(dirname "$0")/.."

x86_64-w64-mingw32-dlltool -d windows/wpcap.def -y windows/libwpcap.a

LIBPCAP_LIBDIR="$(pwd)/windows" \
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
cargo build --release --target x86_64-pc-windows-gnu

echo "Built target/x86_64-pc-windows-gnu/release/wirepulse-agent.exe"
