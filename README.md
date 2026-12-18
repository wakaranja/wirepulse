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

- **One hub**, on a machine that stays on, such as a home server or a desktop. It stores the data and serves the dashboard.
- **An agent on each computer** you want to watch, including the hub's own machine. The hub runs that one itself.

### Requirements

| Part | Needs |
| --- | --- |
| Hub (prebuilt) | Linux x86_64 with glibc 2.35 or newer (Ubuntu 22.04+). Built against 2.39: see [Prebuilt for Linux x86_64](#prebuilt-for-linux-x86_64). |
| Hub (from source) | Rust 1.99+ and Node 22+. The scripts assume Linux (or macOS). |
| Agent on Linux | x86_64 for the prebuilt binary, and libpcap (the installer adds it) |
| Agent on Windows | 64-bit Windows, and [Npcap](https://npcap.com) to count bytes |
| Agent on macOS | Build it from source. libpcap ships with macOS. |
| Network | Every agent must reach the hub on TCP port 8000 |

### 1. Install the hub

**From the prebuilt release (Linux x86_64):**

```sh
tar xzf release/wirepulse-hub-linux-x86_64.tar.gz
cd wirepulse-hub
./start.sh
```

On its first run, `start.sh` creates `.env` with a fresh app key and agent key, sets up the SQLite database, then starts the hub on `0.0.0.0:8000`.

**From source:**

```sh
cd hub
sh scripts/dist.sh          # builds the frontend, the hub and the Linux agent into dist/wirepulse-hub/
cd dist/wirepulse-hub
./start.sh
```

To include the Windows agent in the hub's downloads, run `agent/scripts/build-windows.sh` before `dist.sh`. It needs `rustup target add x86_64-pc-windows-gnu` and `sudo apt install gcc-mingw-w64-x86-64`.

### 2. Create your account

Open `http://<hub-ip>:8000` in a browser. The first visit shows a setup page. Enter your name, email and password to create the only account. After that, setup is closed and the page asks you to sign in.

If the page doesn't load from another computer, open the port on the hub's firewall, for example `sudo ufw allow 8000/tcp`.

### 3. Let the hub's own agent capture traffic

The hub starts an agent for its own machine. To count bytes and not just list connections, that agent needs capture rights. `start.sh` prints the command when they're missing:

```sh
sudo setcap cap_net_raw,cap_net_admin,cap_sys_ptrace,cap_dac_read_search+ep "$(pwd)/wirepulse-agent"
```

Restart the hub afterwards. Replacing the `wirepulse-agent` file, during an update for example, removes these rights, so run the command again. Running the hub as a service (step 4) grants them automatically.

### 4. Run the hub as a service (optional)

To start the hub with the machine and restart it if it stops:

```sh
./start.sh                      # once, so .env and the database exist; then press Ctrl+C
sudo mv ../wirepulse-hub /opt/wirepulse-hub
sudo cp /opt/wirepulse-hub/wirepulse-hub.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now wirepulse-hub
```

The unit grants the capture capabilities to the hub, and the hub's agent inherits them, so step 3 isn't needed. Read the logs with `journalctl -u wirepulse-hub -f`.

### 5. Add your other computers

**The easy way (Windows and Linux).** On the computer you want to add, open the dashboard at the hub's LAN IP, hostname or Tailscale name. Sign in, click **+ Add device**, and run the one command it shows:

- **Windows:** in PowerShell or Command Prompt, opened as administrator. Install Npcap first with its default options, or the agent runs in "sockets only" mode without byte counts.
- **Linux (x86_64, systemd):** in a terminal. It uses `sudo`.

The command downloads the agent from your hub, fills in the hub address and key, and sets the agent to start with the computer. Each install link works for 2 hours. The panel also shows the matching uninstall command.

**Windows, by hand.** Download `/downloads/wirepulse-agent-windows-x86_64.zip` from the hub and unzip it. Double-click `install.cmd`, allow it to run as administrator, and paste the hub address and agent key when it asks. Both are shown in **+ Add device**.

**Linux, by hand.** This uses the unit and settings files from this repository's `agent/packaging/` folder.

```sh
sudo apt install libpcap0.8
curl -fsSLO http://<hub-ip>:8000/downloads/wirepulse-agent-linux-x86_64
sudo install -m 755 wirepulse-agent-linux-x86_64 /usr/local/bin/wirepulse-agent
sudo mkdir -p /etc/wirepulse
sudo cp agent/packaging/agent.env.example /etc/wirepulse/agent.env     # then set the server, key and name in it
sudo cp agent/packaging/wirepulse-agent.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now wirepulse-agent
```

The unit grants the agent its capture rights, so it doesn't need to run as root.

**macOS.** Build the agent on the Mac, install it, and set it to start at boot with launchd:

```sh
cd agent && cargo build --release
sudo install -m 755 target/release/wirepulse-agent /usr/local/bin/
# set the hub address, key and name in packaging/com.wirepulse.agent.plist, then:
sudo cp packaging/com.wirepulse.agent.plist /Library/LaunchDaemons/
sudo launchctl bootstrap system /Library/LaunchDaemons/com.wirepulse.agent.plist
```

### 6. Check that it works

Within a few seconds, each computer appears on the map with its download and upload speeds and its CPU, RAM and temperature line. If a device shows **no capture: sockets only**, its agent lacks capture rights or Npcap. If it never appears, test the connection to the hub from that computer:

```sh
curl http://<hub-ip>:8000/api/version
```

To see what an agent would send without sending it, run `wirepulse-agent --dry-run`.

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

## Prebuilt for Linux x86_64

The `release/` folder has version 0.3.0 builds of the hub and agents. The Linux builds were made against glibc 2.39 (Ubuntu 24.04). On older systems, such as Ubuntu 22.04, they print a `GLIBC_2.39 not found` warning at startup. They have run fine on 22.04 despite it, but if something breaks, build from source:

- `wirepulse-hub-linux-x86_64.tar.gz`: the hub release folder. Run `tar xzf` on it, then `cd wirepulse-hub && ./start.sh`.
- `wirepulse-agent-linux-x86_64`: the agent. Run `chmod +x` on it first.
- `wirepulse-agent-windows-x86_64.zip`: the Windows client, with its installer.

## Running the hub

You need Rust 1.99 or newer (`rustup update`) and Node 22 or newer.

```sh
cd hub
sh scripts/dist.sh                # npm build + cargo build --release → dist/wirepulse-hub/
cd dist/wirepulse-hub
./start.sh                        # first run creates .env, an app key and an agent key, then migrates
```

The hub listens on `0.0.0.0:8000`. Open `http://<hub-ip>:8000` and create your account. The first visit opens a setup page, and that account is the only one.

### The hub watches its own machine

The hub starts `wirepulse-agent` itself, so the machine running the hub always shows up on the dashboard with a **hub** badge. It checks every 5 seconds and restarts the agent if it stops. The agent is started with `--exit-with-parent`, so it stops when the hub stops, and it gets the agent key through an environment variable rather than the command line.

The agent needs capture rights to count bytes. Without them it shows the hub's connections in "sockets only" mode. Give it those rights once with either of these:

- **Running from a terminal:** `sudo setcap cap_net_raw,cap_net_admin,cap_sys_ptrace,cap_dac_read_search+ep ./wirepulse-agent`. `start.sh` prints this command when it's needed.
- **After an update:** copying in a new `wirepulse-agent` binary removes these rights, so run `setcap` again. `release/update-hub.sh` does this for you.
- **Running as a service:** use `wirepulse-hub.service` from the release folder. It grants these capabilities to the hub, and the agent inherits them. Run `./start.sh` once first so `.env` exists, then move the folder to `/opt/wirepulse-hub`.

Set `WIREPULSE_LOCAL_AGENT=off` to turn this off, or set it to a path to use a different agent binary. `WIREPULSE_LOCAL_AGENT_NAME` sets the name the dashboard shows for this machine.

The release folder holds the `wirepulse-hub` and `wirepulse-agent` binaries, `public/`, `resources/views/`, `storage/` and a systemd unit. The SQLite database lives at `storage/app/wirepulse.sqlite`. You can copy the folder anywhere and run it with systemd.

To develop with hot reload, run this:

```sh
cd hub
cp .env.example .env   # set WIREPULSE_AGENT_KEY, APP_ENV=local, APP_DEBUG=true
npm install
cargo run -- key:generate
cargo run -- migrate
npm run dev            # Rust server + Vite
```

### Updating the hub

Stop the hub, then run `release/update-hub.sh`. It unpacks `wirepulse-hub-linux-x86_64.tar.gz` over `release/wirepulse-hub`, keeps your `.env` and database, and restores the agent's capture rights (it asks for your password). Then start the hub again with `./start.sh`.

Agents on other computers don't update themselves. To update one, open **Add device** on that computer and run the install command again.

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

### One-command install (Windows and Linux)

Open the dashboard on the computer you want to add, using the hub's LAN IP, hostname or Tailscale name. Sign in, then click **Add device**. The panel picks your operating system and shows one command, signed by the hub and valid for 2 hours:

| Platform | Install | Remove |
| --- | --- | --- |
| Windows (PowerShell as Administrator) | `irm '<signed link>' \| iex` | `irm 'http://hub:8000/uninstall/windows' \| iex` |
| Windows (Command Prompt as Administrator) | `powershell -NoProfile -ExecutionPolicy Bypass -Command "irm '<signed link>' \| iex"` | same as above, wrapped the same way |
| Linux (x86_64, systemd) | `curl -fsSL '<signed link>' \| sudo sh` | `curl -fsSL 'http://hub:8000/uninstall/linux' \| sudo sh` |

The hub generates the install script on the spot, with its own address and the agent key filled in. The script downloads the agent from the hub's `/downloads/` and sets it to start with the computer:

- **Windows:** it registers a startup task that runs as SYSTEM. If Npcap is missing, it opens the Npcap download page.
- **Linux:** it installs a systemd service with capture rights, and installs libpcap first if needed.

The removal scripts contain no secrets. A tampered or expired install link gets `403`.

A manual package, `/downloads/wirepulse-agent-windows-x86_64.zip` with `install.cmd`, is still available.

The Windows agent loads Npcap's `wpcap.dll` only when needed and looks for it in `System32\Npcap`. So it starts without Npcap, in sockets-only mode, and you don't need Npcap's "WinPcap compatible" option.

To build the Windows agent from Linux, run `agent/scripts/build-windows.sh`. It needs `rustup target add x86_64-pc-windows-gnu` and `sudo apt install gcc-mingw-w64-x86-64`, but not the Npcap SDK. Then run `hub/scripts/dist.sh`, which puts the agents into the hub's downloads.

### Starting with the computer

To start the agent with the computer, use the files in `agent/packaging/`:

- **Linux:** `wirepulse-agent.service` (systemd) with `agent.env.example`
- **macOS:** `com.wirepulse.agent.plist` (launchd)
- **Windows:** `windows/install.cmd`, as described above

Build an agent yourself with `cd agent && cargo build --release`. To build natively on Windows, set `LIBPCAP_LIBDIR` to the Npcap SDK's `Lib\x64` folder first. To get prebuilt binaries for all three platforms, push a `v*` tag and CI will attach them to a GitHub release.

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
