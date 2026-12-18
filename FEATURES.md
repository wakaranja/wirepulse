# WirePulse features

WirePulse shows live network traffic for every computer on your home or office network. You can see which device and which app is using the network, how fast, and who it is talking to. Small agents on each computer report once a second to one hub, which serves a web dashboard.

This file lists everything the application does. To install and run it, see [README.md](README.md).

---

## Live dashboard (`/`)

### Drill down through four levels

| Level | What you see |
| --- | --- |
| **Network** | Every device arranged around the internet, with live download and upload speeds. The machine running the hub has a **hub** badge. |
| **Device** | Every application on that device that is using the network, with its speeds. |
| **Application** | The remote hosts the app talks to, one node for each connection, with resolved names and ports. |
| **Connection** | Remote IP, DNS name, protocol, direction, speed, bytes and state. |

- A side list next to the map shows the same nodes. Each row has download and upload speeds and a rate bar.
- The map shows up to 24 nodes at each level.
- **Forget this device** removes a device from the dashboard and the database. It comes back if its agent reports again.

### Animated traffic map

- **Green** particles are downloads, and **orange** particles are uploads.
- **Line width** follows speed: thin lines for a trickle, wide lines for heavy traffic.
- **Red** particles are unencrypted HTTP going to a host outside your network. Their share of a line matches their share of that line's traffic.
- A device or app with any such connection gets a **red ring** and an `http` badge. The header shows how many of these connections there are across the network.
- Private addresses, link-local addresses and Tailscale's `100.64.0.0/10` range all count as local.
- Plain-HTTP connections show their method and path on the map, for example `GET /search?q=…` or `POST /login`.

### Device health: CPU, memory, heat, storage, battery

Each agent also reports how its machine is doing, once a second.

- **Map labels.** Each device node on the map has a third line, such as `CPU 12% · RAM 48% · 66°C`. The line adds `DISK 98%` once a disk is nearly full. It turns amber or red when anything needs attention.
- **Device list.** Each online device has small CPU, RAM and disk gauges, plus its CPU temperature.
- **System panel.** At the device level, a collapsible **System** panel shows:
  - **CPU:** total use with a two-minute sparkline, a bar for each core, the model, cores and threads, the current clock speed, and the load average (Linux and macOS)
  - **Memory:** use with a sparkline, plus swap
  - **Heat:** a heat level (*Cool* below 65 °C, *Warm* from 65 °C, *Hot* from 80 °C, *Critical* from 90 °C or within 5 °C of the sensor's own critical point), with every temperature sensor listed. The level comes from the CPU's own sensor rather than the hottest one, because some motherboard sensors report junk values.
  - **Storage:** each volume's mount point, file system, SSD or HDD, free space and percentage used. It turns amber at 85 % and red at 95 %. Snap images, container layers and memory file systems are left out.
  - **Battery:** charge level and charging state (Linux laptops)
  - **System facts:** OS and version, kernel, architecture, hostname, uptime, boot time, process count, addresses and agent version
- An offline device shows its last known state, dimmed.
- Agents older than this feature keep working. Their devices show a note asking you to update the agent.

### Connection details and captured data

- At the application level, clicking a connection pins its details card to the left of the map.
- **Inspect captured data**, or clicking any row in the Connections or Log table, opens the inspector. It shows:
  - the source and destination, bytes and packets sent and received, open time, last-packet time, state and direction
  - the **first 4 KB of payload in each direction**. The hub asks the agent for these bytes when you open the inspector, and they arrive with the agent's next report, about a second later.
- **Plain HTTP:** the inspector shows the request or response line, the headers and the body.
  - For a GET, the query parameters appear as a table.
  - For a POST, the form data appears as a table. That covers urlencoded and multipart fields, with uploaded files shown by name and size. JSON bodies are pretty-printed.
- **HTTPS and other protocols** are marked as *scrambled data*. The raw bytes, in hex and text, are one click away.
- Captured data is kept only for recent connections. Each agent keeps the last 500 closed connections.

### Console: Connections and Log

- **Connections** lists the open connections for the selected device or app.
- **Log** is a rolling record of connections as they open and close across the whole network. The hub keeps the latest 3,000 events in memory.
- **Search** matches app, host, IP, port, method or path.
- **Filters** narrow by protocol, HTTP method, direction (in or out), opened or closed, and *plain HTTP to internet*. The panel shows how many rows match.

### Layout and display

- **⤢** gives the map the whole window.
- **⛶** goes full screen. Press Esc to leave.
- **hide** folds the console away.
- **☀ / ☾** switches between dark and light mode.
- The dashboard remembers your theme, layout and console settings between visits.
- Live updates are streamed over server-sent events (`/live`). The header shows whether the connection is live.

### Offline alerts

- When a device stops reporting for 10 seconds (configurable), a notice pops up in the bottom-right corner. This happens on any page. Another notice appears when the device comes back.
- The header shows **N offline**. Clicking it lists those devices and when each was last seen.

---

## History (`/history`)

- Lists every stored connection event, opened and closed, newest first, 100 to a page.
- You can search, and filter by device, time range, opened or closed, protocol, method, direction, and plain HTTP.
- Click a row to open the inspector. Captured data is only available for recent connections.
- History is stored in SQLite (`connection_logs`). The hub writes to the database in batches every 10 seconds, so incoming reports never wait on the disk.
- Anything older than `WIREPULSE_HISTORY_HOURS` (24 by default) is deleted every 10 minutes.

## Reports (`/reports`)

- Covers the last **1 hour, 6 hours, 12 hours or day**, and refreshes every minute.
- **Totals:** downloaded, uploaded, connections, active devices, and plain-HTTP volume.
- **Traffic over time**, stacked by device, with a breakdown when you hover.
- **Data by device and application**: each device expands to show its apps.
- **Activity by hour of day**, in your local time.
- **Devices by connections** and **devices by data used**.
- **Most popular destinations**, with the devices and apps that use them.
- **Top applications** and the **protocol mix**.
- **Devices sending insecure traffic** and the **insecure destinations** they reach.
- The reports are built from per-minute traffic for every app on every device (`traffic_minutes`). Destination figures count only closed connections, because a connection's byte count is final only once it closes.

---

## Adding devices

### Add device panel

- The **Add device** button picks your operating system and shows one command to install the agent, with the hub address and agent key already filled in.
- **Signed install links** are valid for 2 hours. A tampered or expired link gets `403`.
- The hub generates the install script on the spot. The script downloads the agent from the hub's `/downloads/` and sets it to start with the computer.

| Platform | Install | What it sets up |
| --- | --- | --- |
| Windows (PowerShell or Command Prompt, as Administrator) | `irm '<signed link>' \| iex` | A startup task that runs as SYSTEM. If Npcap is missing, it opens Npcap's download page. |
| Linux (x86_64, systemd) | `curl -fsSL '<signed link>' \| sudo sh` | A systemd service with capture rights. It installs libpcap first if needed. |

- Each platform has a one-line uninstall command (`/uninstall/windows`, `/uninstall/linux`). These scripts contain no secrets.
- A manual Windows package is also available: a zip with `install.cmd`.
- Startup files for running the agent manually are in `agent/packaging/`: systemd for Linux, launchd for macOS and a script for Windows.

### The hub watches its own machine

- The hub starts its own `wirepulse-agent`, so the hub's machine always appears on the dashboard, marked **hub**.
- The hub checks this agent every 5 seconds and restarts it if it has stopped. The agent stops when the hub stops.
- The hub passes the agent key through an environment variable, never on the command line.
- `WIREPULSE_LOCAL_AGENT` controls this agent: `off` disables it, and a path picks a different binary. `WIREPULSE_LOCAL_AGENT_NAME` sets the name the dashboard shows for this machine.

---

## Routers

The hub reads routers over the network every 5 seconds, without changing anything on them.

- **OpenWrt** (ubus), **MikroTik RouterOS 7** (REST) and **most other routers** (SNMP v2c)
- Router health, internet speed and addresses, interfaces, Wi-Fi networks and every connected client
- Clients that also run an agent are marked
- Ready-made commands create a read-only user on the router. Passwords are stored encrypted.
- The form recognises the hub's own gateway when it is OpenWrt or RouterOS

---

## The agent

Runs on **Linux, macOS and Windows**. It is a single Rust binary.

- **Per-connection bytes:** libpcap or Npcap captures headers plus the first 2 KB of each packet. The agent adds up the bytes for each connection, identified by protocol and local and remote address and port.
- **Process attribution:** every second, the agent reads the OS socket table and matches each connection to a process. It remembers each connection's owner, so a closing socket keeps its app name.
- **Hostnames,** in order of preference: DNS answers seen on the wire, the TLS server name (SNI), the HTTP `Host` header, then a reverse DNS lookup.
- **Protocol detection:** HTTP, TLS and SSH are recognised from the payload. QUIC, DNS, NTP and others are recognised by port. The agent never reads HTTPS contents, only the hostname.
- **Sockets-only fallback:** without libpcap or admin rights, the agent still lists TCP connections, without byte counts. The dashboard marks the device as *sockets only*.
- **Interfaces:** by default the agent captures on every physical interface. It skips loopback, Docker and VM bridges, and VPN tunnels such as `tailscale0`, so no traffic is counted twice.
- **Stable identity:** each agent keeps its device ID in a file, so it stays the same device after a restart.
- **Windows:** the agent loads Npcap only when it needs it, so it still starts without Npcap, in sockets-only mode.

| Option | Purpose |
| --- | --- |
| `--server`, `--key`, `--name` | Hub address, agent key and display name. These can also be set with `WIREPULSE_SERVER`, `WIREPULSE_KEY` and `WIREPULSE_NAME`. |
| `--interface eth0,wlan0` | Capture only on these interfaces |
| `--list-interfaces` | List the interfaces the agent can capture on |
| `--dry-run` | Print reports as JSON instead of sending them |
| `--exit-with-parent <pid>` | Stop when the given process ends |
| `--id-file` | Where to keep the device ID (`WIREPULSE_ID_FILE`) |

---

## Security and access

- **A single account.** The first visit opens a setup page that creates the only account. After that, setup is closed.
- **Sign-in** has a *keep me signed in* option. Failed attempts are limited to 5 a minute for each email and IP address.
- Every page and the live stream require you to be signed in.
- **Agents** authenticate with a shared bearer key (`WIREPULSE_AGENT_KEY`). `start.sh` generates this key on the first run.
- **Host allow-list:** `WIREPULSE_HOSTS` limits which hostnames and addresses the dashboard answers on. If it's empty, the dashboard answers on any of them, which suits a LAN IP, a hostname and a Tailscale name alike.

## Running and deployment

- The hub is a single Rust binary with a React frontend, and it needs no external services. Device data, the account and history all live in one SQLite file (`storage/app/wirepulse.sqlite`).
- `start.sh` handles the first run: it creates `.env`, generates the keys and runs the migrations. If the agent lacks capture rights, it prints the one-time `setcap` command that grants them.
- A systemd unit (`wirepulse-hub.service`) runs the hub as a service and grants it capture rights. The hub's own agent inherits these rights.
- Prebuilt releases are available for Linux x86_64, plus a Windows agent package. CI builds the agents for all three platforms when a `v*` tag is pushed.
- `GET /api/version` reports the hub version.

### Settings (`.env`)

| Variable | Default | Meaning |
| --- | --- | --- |
| `WIREPULSE_AGENT_KEY` | (required) | Shared secret that every agent sends |
| `WIREPULSE_LOCAL_AGENT` | (empty) | The hub's own agent: empty finds it next to the hub, a path picks a binary, `off` disables it |
| `WIREPULSE_LOCAL_AGENT_NAME` | hostname | Dashboard name for the hub's machine |
| `WIREPULSE_HOSTS` | (empty) | Hostnames and IPs the dashboard answers on |
| `WIREPULSE_HISTORY_HOURS` | `24` | Hours of history kept for the History and Reports pages |
| `WIREPULSE_OFFLINE_AFTER` | `10` | Seconds without a report before a device shows as offline |
| `SERVER_HOST` / `SERVER_PORT` | `0.0.0.0` / `8000` | Where the hub listens |

---

## Not yet supported

- Very short-lived processes, such as a `curl` that exits in under a second, can show as `unknown`.
- Phones, TVs and other devices that can't run an agent appear only in a router's client list, without their traffic or apps.
- All agents share one key. Per-device keys and revoking a device's key are planned.
