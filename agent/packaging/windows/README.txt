WirePulse agent for Windows
===========================

1. Install Npcap from https://npcap.com (default options are fine).
   Without it the agent still runs, but shows connections without byte counts.
2. Double-click install.cmd and allow it to run as administrator.
3. Paste the hub address and agent key from the dashboard ("Add device").

The agent runs as SYSTEM from C:\Program Files\WirePulse, starts with Windows,
and restarts if it stops. To remove it, run uninstall.ps1 in that folder as administrator.

Run it by hand (elevated prompt):
  wirepulse-agent.exe --server http://192.168.1.10:8000 --key <key> --name "My PC"
  wirepulse-agent.exe --list-interfaces
  wirepulse-agent.exe --dry-run
