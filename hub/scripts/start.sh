#!/usr/bin/env sh
# Starts the WirePulse hub from a release folder. On first run it creates .env with fresh keys.
# With --setup it only does that, then exits.
set -e
cd "$(dirname "$0")"

if [ ! -f .env ]; then
    cp .env.example .env
    agent_key=$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')
    sed -i.bak "s/^WIREPULSE_AGENT_KEY=.*/WIREPULSE_AGENT_KEY=$agent_key/" .env && rm -f .env.bak
    ./wirepulse-hub key:generate --force >/dev/null
    echo "Created .env with a new app key and agent key."
fi

mkdir -p storage/app storage/logs storage/framework

if [ "${1:-}" = "--setup" ]; then
    exit 0
fi

# The hub starts ./wirepulse-agent to watch this machine. Without capture rights it can only list
# connections, so offer the one-time command that lets it capture packets without running as root.
if [ "$(uname)" = "Linux" ] && [ -x ./wirepulse-agent ] && [ "$(id -u)" != "0" ] \
    && ! getcap ./wirepulse-agent 2>/dev/null | grep -q cap_net_raw; then
    echo "Tip: to let the hub's own agent capture traffic, run once:"
    echo "  sudo setcap cap_net_raw,cap_net_admin,cap_sys_ptrace,cap_dac_read_search+ep $(pwd)/wirepulse-agent"
fi
./wirepulse-hub migrate --force
exec ./wirepulse-hub
