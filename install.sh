#!/bin/sh
# Installs the WirePulse hub as a systemd service, or updates it, keeping its .env and database:
#   curl -fsSL https://github.com/wakaranja/wirepulse/releases/latest/download/install.sh | sudo sh
# WIREPULSE_TARBALL can name another hub archive (a URL, or file:// and a path).
set -eu

url=${WIREPULSE_TARBALL:-https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-hub-linux-x86_64.tar.gz}
dir=/opt/wirepulse-hub
unit=/etc/systemd/system/wirepulse-hub.service

say() { echo "WirePulse: $*"; }
die() { echo "WirePulse: $*" >&2; exit 1; }

# Reads one setting from the hub's .env, or prints the default.
setting() {
    value=$(sed -n "s/^$1=//p" "$dir/.env" 2>/dev/null | tail -n 1 | tr -d "\"'\r")
    echo "${value:-$2}"
}

answers() { curl -fs -m 2 -o /dev/null "http://127.0.0.1:$1/api/version"; }

# Everything runs from main, called on the last line, so a download cut short runs nothing.
main() {
    [ "$(id -u)" = 0 ] || die "run this with sudo."
    [ "$(uname -s)" = Linux ] || die "the hub runs on Linux."
    case "$(uname -m)" in
        x86_64 | amd64) ;;
        *) die "the prebuilt hub is x86_64 only. Build it from source on $(uname -m)." ;;
    esac
    [ -d /run/systemd/system ] || die "this needs systemd. Without it, unpack the hub and run ./start.sh."
    command -v apt-get >/dev/null || die "this installer supports Ubuntu 22.04+, Debian 12+ and systems based on them."
    glibc=$(getconf GNU_LIBC_VERSION | cut -d' ' -f2)
    [ "$(printf '%s\n' 2.34 "$glibc" | sort -V | head -n 1)" = 2.34 ] ||
        die "this system is too old (glibc $glibc, needs 2.34). Use Ubuntu 22.04+ or Debian 12+."

    missing=
    command -v curl >/dev/null || missing="$missing curl ca-certificates"
    ldconfig -p | grep -q 'libpcap\.so\.0\.8' || missing="$missing libpcap0.8"
    [ -e /usr/share/zoneinfo/UTC ] || missing="$missing tzdata"
    if [ -n "$missing" ]; then
        say "installing$missing"
        export DEBIAN_FRONTEND=noninteractive
        # shellcheck disable=SC2086
        { apt-get update && apt-get install -y $missing; } </dev/null >/dev/null || die "could not install$missing."
    fi

    port=$(setting SERVER_PORT 8000)
    if ! systemctl is-active --quiet wirepulse-hub && answers "$port"; then
        die "a hub is already running on port $port outside the service. Stop it, then run this again.
  To keep its devices and history, first move its folder to $dir."
    fi

    mkdir -p /opt
    staging=$(mktemp -d /opt/.wirepulse-hub.XXXXXX)
    trap 'rm -rf "$staging"' EXIT
    trap 'exit 1' HUP INT TERM
    say "downloading the hub"
    curl -fsSL "$url" -o "$staging/hub.tar.gz" || die "download failed: $url"
    tar xzf "$staging/hub.tar.gz" -C "$staging" --no-same-owner || die "the download is damaged."
    new=$staging/wirepulse-hub
    for file in wirepulse-hub wirepulse-agent start.sh wirepulse-hub.service .env.example public/build; do
        [ -e "$new/$file" ] || die "the download has no $file."
    done

    # Nothing on the system changes before this point.
    systemctl stop wirepulse-hub 2>/dev/null || true
    mkdir -p "$dir"
    rm -rf "$dir/public/build"
    # Replace files rather than write into them: an agent from a hub that just stopped may still be running.
    cp -a --remove-destination "$new/." "$dir/"
    chown -R root:root "$dir"
    chmod 755 "$dir"
    "$dir/start.sh" --setup
    chmod 600 "$dir/.env"

    cp "$dir/wirepulse-hub.service" "$unit"
    chmod 644 "$unit"
    systemctl daemon-reload
    systemctl enable wirepulse-hub >/dev/null 2>&1
    systemctl start wirepulse-hub || true

    port=$(setting SERVER_PORT 8000)
    tries=0
    until systemctl is-active --quiet wirepulse-hub && answers "$port"; do
        tries=$((tries + 1))
        if [ "$tries" -ge 60 ]; then
            journalctl -u wirepulse-hub -n 20 --no-pager >&2 || true
            die "the hub did not start. Its latest log lines are above."
        fi
        sleep 0.5
    done

    version=$(curl -fs "http://127.0.0.1:$port/api/version" | sed 's/.*"wirepulse":"\([^"]*\)".*/\1/')
    address=$(hostname -I 2>/dev/null | cut -d' ' -f1)
    say "hub $version is running and starts with this machine."
    echo "  Dashboard: http://${address:-localhost}:$port"
    echo "  Logs:      journalctl -u wirepulse-hub -f"
    if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q '^Status: active'; then
        echo "  Firewall:  if other computers can't connect, run: sudo ufw allow $port/tcp"
    fi
}

main "$@"
