#!/usr/bin/env sh
# Builds a release folder (dist/wirepulse-hub) holding the binary and the few files it reads at runtime.
set -e
cd "$(dirname "$0")/.."

npm ci
npm run build
cargo build --release
(cd ../agent && cargo build --release)

out=dist/wirepulse-hub
rm -rf "$out"
mkdir -p "$out/resources" "$out/storage/app" "$out/storage/logs" "$out/storage/framework"
cp target/release/wirepulse-hub "$out/"
cp ../agent/target/release/wirepulse-agent "$out/"
cp scripts/wirepulse-hub.service "$out/"
cp -R public "$out/public"
cp -R resources/views "$out/resources/views"
cp .env.example "$out/.env.example"
cp scripts/start.sh "$out/start.sh"

# Agent downloads served by the hub at /downloads/, linked from the "Add device" panel.
downloads="$out/public/downloads"
mkdir -p "$downloads"
cp ../agent/target/release/wirepulse-agent "$downloads/wirepulse-agent-linux-x86_64"
windows_exe=../agent/target/x86_64-pc-windows-gnu/release/wirepulse-agent.exe
if [ -f "$windows_exe" ]; then
    staging=$(mktemp -d)
    mkdir "$staging/wirepulse-agent"
    cp "$windows_exe" ../agent/packaging/windows/* "$staging/wirepulse-agent/"
    (cd "$staging" && zip -qr wirepulse-agent-windows-x86_64.zip wirepulse-agent)
    mv "$staging/wirepulse-agent-windows-x86_64.zip" "$downloads/"
    cp "$windows_exe" "$downloads/wirepulse-agent.exe"
    rm -rf "$staging"
else
    echo "No Windows agent build: run ../agent/scripts/build-windows.sh to include it"
fi
chmod +x "$out/start.sh" "$out/wirepulse-hub" "$out/wirepulse-agent"

echo "Release folder ready: $out"
echo "Copy it anywhere and run ./start.sh"
