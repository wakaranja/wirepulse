# WirePulse

WirePulse shows live network traffic for every device on your home or office network, along with each device's health: CPU, memory, heat, storage and battery.
Small agents on each computer report once a second to a central hub. The hub is a Laravel Rust web app with a React dashboard.

For a complete list of what it does, see [FEATURES.md](FEATURES.md).

```
 ┌───────────── agent (Rust) ─────────────┐        HTTP POST, once a second       ┌──────── hub (Laravel Rust) ────────┐
 │ packet capture (libpcap / Npcap)       │  ───────────────────────────────────▶ │ /api/agent/report (bearer key)     │
 │ socket table → process (netstat2)      │                                       │ live state in memory               │
 │ DNS answers, TLS SNI, HTTP Host        │                                       │ devices in SQLite                  │
 │ CPU, memory, sensors, disks (sysinfo)  │                                       │                                    │
 └────────────────────────────────────────┘                                       │ /live  server-sent events ──▶ React│
                                                                                  └────────────────────────────────────┘
```

## Installation

A WirePulse setup has two parts:

- **One hub**, on a Linux machine that stays on, such as a home server or a desktop. It stores the data and serves the dashboard.
- **An agent on each computer** you want to watch. The hub runs the one for its own machine, and the dashboard gives you a command for the others.

### Quick start

On the hub machine (Ubuntu 22.04 or newer, x86_64):

```sh
sudo apt install -y curl libpcap0.8 tzdata
curl -fsSL https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-hub-linux-x86_64.tar.gz | tar xz
cd wirepulse-hub && ./start.sh
```

Then open `http://<hub-ip>:8000` and create your account. Do this straight away: the first visitor gets the setup page, and the account they create is the only one.

The first run creates `.env` with a fresh app key and agent key, and sets up the SQLite database. On Ubuntu 22.04 you also see ``weak version `GLIBC_2.39' not found``. You can ignore it.

If the page doesn't load from another computer, open the port on the hub's firewall, for example `sudo ufw allow 8000/tcp`.

Until the next step, the hub's own machine lists its connections without byte counts.

### Keep the hub running (recommended)

This starts the hub with the machine, restarts it if it stops, and lets its agent count bytes. Press Ctrl+C to stop the hub, then run this from inside the `wirepulse-hub` folder:

```sh
cd ..
sudo mv wirepulse-hub /opt/
sudo chown -R root:root /opt/wirepulse-hub      # the service can't write to its database without this
sudo chmod 600 /opt/wirepulse-hub/.env          # it holds the app key and the agent key
sudo cp /opt/wirepulse-hub/wirepulse-hub.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now wirepulse-hub
```

Read the logs with `journalctl -u wirepulse-hub -f`.

To keep running the hub from a terminal instead, give its agent capture rights once, then restart the hub:

```sh
sudo setcap cap_net_raw,cap_net_admin,cap_sys_ptrace,cap_dac_read_search+ep "$(pwd)/wirepulse-agent"
```

### Add your other computers

On the computer you want to add, open the dashboard at the hub's LAN IP, hostname or Tailscale name. Sign in, click **+ Add device**, and run the one command it shows. It downloads the agent from your hub, fills in the address and key, and starts the agent with the computer.

- **Linux (x86_64, systemd):** run it in a terminal. It uses `sudo`, and installs libpcap if needed.
- **Windows (64-bit):** run it in PowerShell or Command Prompt, opened as administrator. Install [Npcap](https://npcap.com) first with its default options, or the agent lists connections without byte counts.
- **macOS and Linux on ARM:** [install the agent by hand](#installing-an-agent-by-hand).

Each install link works for 2 hours. The panel also shows the matching uninstall command.

**Windows needs one extra step on the hub.** The hub download on GitHub doesn't include the Windows agent, so add it once:

```sh
sudo apt install -y unzip
cd /opt/wirepulse-hub/public/downloads
sudo curl -fsSLO https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-agent-windows-x86_64.zip
sudo unzip -o wirepulse-agent-windows-x86_64.zip wirepulse-agent.exe
```

Reload the dashboard and the Windows command appears in **+ Add device**. Or skip this and [install by hand](#installing-an-agent-by-hand) on the Windows PC.

### Check that it works

Within a few seconds, each computer appears on the map with its download and upload speeds and its CPU, RAM and temperature line. If a device shows **no capture: sockets only**, its agent lacks capture rights or Npcap. If it never appears, test the connection to the hub from that computer:

```sh
curl http://<hub-ip>:8000/api/version
```

### Updating

**The hub, as a service.** The new files go over the old ones. Your `.env` and database stay.

```sh
sudo systemctl stop wirepulse-hub
curl -fsSL https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-hub-linux-x86_64.tar.gz | sudo tar xz -C /opt --no-same-owner
sudo systemctl start wirepulse-hub
```

**The hub, from a terminal.** Stop it, run the quick start's `curl` command again from the folder that contains `wirepulse-hub`, run the `setcap` command again (a new agent file loses its rights), then start it.

If you added the Windows agent to the hub, repeat that step too.

**Agents** don't update themselves. Open **+ Add device** on that computer and run the install command again.

### Uninstalling

- **An agent:** run the uninstall command from **+ Add device**. On Windows, you can also run `uninstall.ps1` from `C:\Program Files\WirePulse` as administrator. Then click **Forget this device** on the dashboard.
- **The hub service:** `sudo systemctl disable --now wirepulse-hub`, then delete `/etc/systemd/system/wirepulse-hub.service` and `/opt/wirepulse-hub`. Deleting that folder also deletes the database.

## What you see

You can drill down through four levels:

1. **Network.** Every device around the internet, with live download and upload speeds.
2. **Device.** Every application on that device that is using the network.
3. **Application.** The remote hosts the app talks to, with resolved names and ports.
4. **Connections and log.** Each connection's remote IP, DNS name, protocol, direction, speed, bytes and state. A rolling log records connections as they open and close.

At the application level, each connection is its own node. Click one to pin its details to the left of the map. Click **Inspect captured data**, or any row in the Connections or Log table, to see the source, the destination and the captured packet data (the first 4 KB each way). Plain HTTP shows the request or response line, the headers and the body. HTTPS and anything else are marked as scrambled data, with the raw bytes one click away.

Plain-HTTP connections show their method and path, such as `GET /search?q=…` or `POST /login`, on the map, in the tables and on the pinned card. The inspector lays out GET query parameters, and for a POST it shows the form data: urlencoded and multipart fields as a table (uploaded files appear by name and size), and JSON bodies pretty-printed.

The Connections and Log tables have a search box and filters. The search matches app, host, IP, port, method or path, and you can narrow by protocol, method, direction, opened/closed and "plain HTTP to internet". The panel shows how many rows match.

### Device health

Every agent from 0.3.0 on also reports how its machine is doing, once a second:

- **On the map,** each device has an extra line, such as `CPU 12% · RAM 48% · 66°C`. It adds `DISK 98%` once a disk is nearly full. The line turns amber or red when something needs attention.
- **In the device list,** each device has small CPU, RAM and disk gauges, plus its CPU temperature.
- **At the device level,** a collapsible **System** panel shows:
  - **CPU:** use with a two-minute chart, a bar for each core, the model, cores and threads, clock speed and load average
  - **Memory:** use with a chart, plus swap
  - **Heat:** a heat level (Cool, Warm, Hot or Critical) and every temperature sensor
  - **Storage:** each volume's free space
  - **Battery:** charge level and state
  - **System facts:** OS, kernel, uptime, boot time and process count

The heat level comes from the CPU's own sensor (package or die), not the hottest sensor, because some motherboard sensors report junk values. An offline device shows its last known state, dimmed. Agents older than 0.3.0 still work, but they send no health data.

### Routers

The Routers page (`/routers`) reads your router over the network, so you also see phones, TVs and other devices that can't run an agent. The hub polls each router every 5 seconds, and only reads. It shows:

- **Router:** CPU, memory, temperature, tracked connections, model, system version and uptime
- **Internet:** live speed with a short chart, public address, gateway and DNS
- **Clients:** name, IP, MAC, connected or away, Wi-Fi signal and link speed, and DHCP lease. Clients that run a WirePulse agent carry a badge.
- **Interfaces and Wi-Fi networks:** state, addresses, speed and totals

| Type | Read through | Needs |
| --- | --- | --- |
| OpenWrt | ubus over HTTP (`/ubus`) | LuCI, which most builds include |
| MikroTik | RouterOS REST API (`/rest`) | RouterOS 7.1 or newer, with the `www` or `www-ssl` service on |
| Other | SNMP v2c | SNMP turned on. Gives no client names, Wi-Fi details or leases. |

Click **+ Add router**. For OpenWrt and MikroTik the form shows commands that create a read-only user. Use that user rather than `root`: it can't change anything, and on OpenWrt it can read CPU use and wired clients, which the web interface doesn't give `root`.

Passwords are encrypted in the database with `APP_KEY`, so keep that key when you move the hub. Use an `https://` address where the router supports it, because over plain HTTP the password crosses your network unencrypted. After a failed read the hub waits 30 seconds before trying again.

Routers supplied by internet providers usually offer none of these interfaces, so the hub can't read them.

### History, reports and offline alerts

**Where logs are stored.** The live log on the map page is held in memory: the latest 3,000 events. The hub also saves every connection it sees, opened and closed, to the `connection_logs` table in its SQLite database (`storage/app/wirepulse.sqlite`). Next to that it saves per-minute traffic for every app on every device in `traffic_minutes`. Writes go out in batches every 10 seconds, so reports never wait on the disk. Every 10 minutes the hub deletes anything older than `WIREPULSE_HISTORY_HOURS`, which defaults to 24, so the database can't grow without limit.

**History page (`/history`).** Every stored event, newest first, 100 to a page. You can search, and filter by device, time range, opened/closed, protocol, method, direction and plain HTTP. Click a row for the inspector. Captured data is only available for recent connections.

**Reports page (`/reports`).** Covers the last 1 hour, 6 hours, 12 hours or day, and refreshes every minute:
- total downloaded, total uploaded, connections, active devices and plain-HTTP volume
- traffic over time, stacked by device, with a hover breakdown
- data by device, expandable to each app
- activity by hour of day, in your local time
- devices ranked by connections and by data used
- the most popular destinations, with the devices and apps using them
- top applications and the protocol mix
- devices sending insecure traffic, and the insecure destinations they reach

Destination figures count closed connections, because bytes are final only when a connection closes.

**Offline alerts.** When a device stops reporting, a notice pops up in the bottom-right corner, on any page. Another appears when it comes back. The header shows "N offline", and clicking it lists those devices with when each was last seen.

The ⤢ button gives the map the whole window, ⛶ makes it full screen, and "hide" folds the console away. The ☀/☾ button switches between dark and light mode, and the dashboard remembers your choice.

The animated lines work like this:

- **Green** particles are downloads and **orange** particles are uploads.
- **Line width** follows speed: thin for a trickle, wide for heavy traffic.
- **Red** particles are unencrypted HTTP going to a host outside your network. Their share of a line matches their share of that line's traffic.
- A device or app with any such connection gets a red ring. The header also shows a count of these connections.
- Private addresses, link-local addresses and Tailscale's 100.64.0.0/10 range all count as local.

## Layout

| Folder | What it is |
| --- | --- |
| `protocol/` | Rust crate with the report format shared by the agent and the hub |
| `agent/` | `wirepulse-agent`, which runs on Linux, Windows and macOS |
| `hub/` | `wirepulse-hub`: a Laravel Rust app, Inertia + React + Tailwind frontend, SQLite |
| `.github/workflows/release.yml` | GitHub Actions workflow. On every push and pull request it tests and builds the agent for Linux (x86_64 and arm64), macOS (Apple silicon and Intel) and Windows, and the hub release folder. Pushing a `v*` tag also attaches the builds to a GitHub release. |

## Running the hub

### The hub watches its own machine

The hub starts `wirepulse-agent` itself, so the machine running the hub always shows up on the dashboard with a **hub** badge. It checks every 5 seconds and restarts the agent if it stops. The agent is started with `--exit-with-parent`, so it stops when the hub stops, and it gets the agent key through an environment variable rather than the command line.

The agent needs capture rights to count bytes. The systemd unit grants them to the hub, and the agent inherits them. From a terminal, use the `setcap` command that `start.sh` prints.

Set `WIREPULSE_LOCAL_AGENT=off` to turn this off, or set it to a path to use a different agent binary. `WIREPULSE_LOCAL_AGENT_NAME` sets the name the dashboard shows for this machine.

### Building from source

You need Rust 1.99 or newer (`rustup update`), Node 22 or newer, and `libpcap-dev`.

```sh
cd hub
sh scripts/dist.sh                # frontend, hub and Linux agent → dist/wirepulse-hub/
cd dist/wirepulse-hub
./start.sh
```

You can copy the `wirepulse-hub` folder anywhere. The SQLite database lives in it, at `storage/app/wirepulse.sqlite`.

To include the Windows agent in the hub's downloads, run `agent/scripts/build-windows.sh` before `dist.sh`. It needs `rustup target add x86_64-pc-windows-gnu` and `sudo apt install gcc-mingw-w64-x86-64 zip`, but not the Npcap SDK.

To develop with hot reload, run this:

```sh
cd hub
cp .env.example .env   # set WIREPULSE_AGENT_KEY, APP_ENV=local, APP_DEBUG=true
npm install
cargo run -- key:generate
cargo run -- migrate
npm run dev            # Rust server + Vite
```

### Hub settings (`.env`)

| Variable | Default | Meaning |
| --- | --- | --- |
| `WIREPULSE_AGENT_KEY` | (required) | Shared secret every agent sends |
| `WIREPULSE_LOCAL_AGENT` | (empty) | Agent the hub runs on its own machine: empty finds it next to the hub, a path picks a binary, `off` disables it |
| `WIREPULSE_LOCAL_AGENT_NAME` | hostname | Dashboard name for the hub's machine |
| `WIREPULSE_HOSTS` | (empty) | Hostnames/IPs the dashboard answers on; empty answers on any |
| `WIREPULSE_HISTORY_HOURS` | `24` | Hours of connection history and traffic kept for the History and Reports pages |
| `WIREPULSE_OFFLINE_AFTER` | `10` | Seconds without a report before a device shows as offline |
| `SERVER_HOST` / `SERVER_PORT` | `0.0.0.0` / `8000` | Where the hub listens |
| `DATABASE_URL` | `sqlite://storage/app/wirepulse.sqlite?mode=rwc` | Device list and the login account |

## Running an agent

The dashboard's **Add device** button shows the exact command, with your hub address and key already filled in.

```sh
sudo ./wirepulse-agent --server http://192.168.1.10:8000 --key <agent-key> --name "Sam's laptop"
```

| Platform | Needs |
| --- | --- |
| Linux | `libpcap` (`sudo apt install libpcap0.8`). Run as root, or with `CAP_NET_RAW`, `CAP_NET_ADMIN`, `CAP_SYS_PTRACE` and `CAP_DAC_READ_SEARCH` (the systemd unit sets these). |
| macOS | Nothing extra, since libpcap ships with macOS. Run with `sudo`. |
| Windows | [Npcap](https://npcap.com), default options. Use the installer below. |

Other options:

- `--list-interfaces` lists the interfaces it can capture on.
- `--interface eth0,wlan0` captures only on those interfaces.
- `--dry-run` prints reports as JSON instead of sending them.
- `--exit-with-parent <pid>` stops the agent when that process ends. The hub uses this for its own agent.

By default the agent captures on every physical interface. It skips loopback, Docker/VM bridges and VPN tunnels (including `tailscale0`), because that traffic is already counted on the physical interface.

### What the one-command install does

The hub generates the install script on the spot, with its own address and the agent key filled in. The script downloads the agent from the hub's `/downloads/` and sets it to start with the computer:

- **Windows:** it registers a startup task that runs as SYSTEM. If Npcap is missing, it opens the Npcap download page.
- **Linux:** it installs a systemd service with capture rights, and installs libpcap first if needed.

The link is signed by the hub and valid for 2 hours. A tampered or expired link gets `403`. The removal scripts contain no secrets.

The Windows agent loads Npcap's `wpcap.dll` only when needed and looks for it in `System32\Npcap`. So it starts without Npcap, in sockets-only mode, and you don't need Npcap's "WinPcap compatible" option.

### Installing an agent by hand

The hub address and agent key are in **+ Add device**. All agent downloads are on the [latest release](https://github.com/wakaranja/wirepulse/releases/latest).

**Linux.** For ARM, replace `x86_64` with `arm64`:

```sh
sudo apt install -y curl libpcap0.8
mkdir wirepulse-agent && cd wirepulse-agent
curl -fsSL https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-agent-linux-x86_64.tar.gz | tar xz
sudo install -m 755 wirepulse-agent /usr/local/bin/
sudo install -D -m 600 agent.env.example /etc/wirepulse/agent.env
sudo nano /etc/wirepulse/agent.env              # set the server, key and name
sudo cp wirepulse-agent.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now wirepulse-agent
```

**macOS** (Apple silicon or Intel):

```sh
mkdir wirepulse-agent && cd wirepulse-agent
curl -fsSL https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-agent-macos-$(uname -m).tar.gz | tar xz
sudo install -d /usr/local/bin && sudo install -m 755 wirepulse-agent /usr/local/bin/
nano com.wirepulse.agent.plist                  # set the server, key and name
sudo install -m 600 -o root -g wheel com.wirepulse.agent.plist /Library/LaunchDaemons/
sudo launchctl bootstrap system /Library/LaunchDaemons/com.wirepulse.agent.plist
```

**Windows.** Download [wirepulse-agent-windows-x86_64.zip](https://github.com/wakaranja/wirepulse/releases/latest/download/wirepulse-agent-windows-x86_64.zip) and unzip it. Double-click `install.cmd`, allow it to run as administrator, and paste the hub address and agent key when it asks.

### Building an agent

Run `cd agent && cargo build --release`. Linux needs `libpcap-dev`. To build natively on Windows, set `LIBPCAP_LIBDIR` to the Npcap SDK's `Lib\x64` folder first. To build the Windows agent from Linux, see [Building from source](#building-from-source).

## How the agent works

- **Bytes per connection:** libpcap captures packet headers, plus the first 2 KB of each packet. The agent adds up the bytes for each 5-tuple (protocol, local and remote address, local and remote port).
- **Process attribution:** each second, the agent reads the OS socket table (netstat2) and matches it to processes (sysinfo). It remembers a connection's owner, so a closing socket keeps its app name.
- **Names:** these come from, in order, DNS answers it sees on the wire, the TLS ClientHello server name (SNI), the HTTP `Host` header, and finally a reverse DNS lookup.
- **Protocols:** HTTP, TLS and SSH are recognised from the payload, and QUIC, DNS, NTP and others from their ports. HTTPS contents are never read. The agent sees only the hostname.
- **System health:** every report also carries CPU, memory and swap use, gathered with sysinfo. Temperatures are read every 5 seconds and disks every 30, and battery on every report. Snap images, container layers and memory-backed file systems are skipped. Temperatures come from hwmon on Linux, IOKit on macOS and WMI on Windows. Battery comes from `/sys/class/power_supply` and is reported on Linux only.
- **Fallback:** if it can't capture packets (no libpcap or no admin rights), the agent switches to *sockets-only* mode. It lists TCP connections without byte counts, and the dashboard marks the device as "sockets only".

## Limits of this first version

- **Very short-lived processes** (a `curl` that exits in under a second) can show as `unknown`, because they're gone before the next socket-table read.
- **Phones, TVs and other devices without an agent** appear only in the client list on the Routers page, without their traffic or apps. The next step is to read router flow data (NetFlow/sFlow from OpenWrt or MikroTik) or DNS logs.
- **Health data gaps:** battery is reported on Linux only. Windows reads temperatures only when the agent runs as administrator or SYSTEM, as the installer sets it up. Many virtual machines have no temperature sensors.
- **One shared agent key.** Per-device keys and revoking a device are next on the list.

## License

WirePulse is released under the [MIT License](LICENSE).

The hub started from the Laravel for Rust application template, which is also MIT licensed. Its copyright notice is kept in [`hub/LICENSE.md`](hub/LICENSE.md), as that license requires.
