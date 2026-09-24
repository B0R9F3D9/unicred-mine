#!/usr/bin/env python3
"""
Cluster SSH Supervisor for UNICRED Miner
Manages reverse SSH tunnels and remote GPU workers for dozens of rented servers.

Usage:
    python3 scripts/cluster_ssh.py start    # Deploy and start all servers in servers.txt
    python3 scripts/cluster_ssh.py status   # Check status of remote workers
    python3 scripts/cluster_ssh.py stop     # Stop remote workers and close SSH tunnels
"""

import os
import sys
import time
import subprocess
import signal
import re

SERVERS_FILE = "servers.txt"
COORD_PORT = 9333

def parse_server_line(line):
    line = line.strip()
    if not line or line.startswith("#"):
        return None

    parts = line.split()
    target = parts[0]
    extra_args = parts[1:]

    # Parse user@host:port or user@host
    user = "root"
    port = "22"
    if "@" in target:
        user, host_part = target.split("@", 1)
    else:
        host_part = target

    if ":" in host_part:
        host, port = host_part.split(":", 1)
    else:
        host = host_part

    return {
        "user": user,
        "host": host,
        "port": port,
        "extra_args": extra_args,
        "raw": line,
        "name": f"{host}_{port}"
    }

def get_servers():
    if not os.path.exists(SERVERS_FILE):
        print(f"Error: {SERVERS_FILE} not found!")
        print(f"Please create {SERVERS_FILE} (see servers.txt.example).")
        sys.exit(1)

    servers = []
    with open(SERVERS_FILE, "r") as f:
        for line in f:
            parsed = parse_server_line(line)
            if parsed:
                servers.append(parsed)
    return servers

def run_cmd(cmd, desc="", check=True):
    print(f"[{desc}] Running: {' '.join(cmd)}")
    res = subprocess.run(cmd, capture_output=True, text=True)
    if check and res.returncode != 0:
        print(f"[{desc}] FAILED (exit {res.returncode}): {res.stderr.strip()}")
    return res

def deploy_server(s):
    print(f"\n---> Connecting to {s['user']}@{s['host']}:{s['port']}...")
    ssh_base = ["ssh", "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=10", "-p", s['port']] + s['extra_args']
    scp_base = ["scp", "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=10", "-P", s['port']] + s['extra_args']
    target = f"{s['user']}@{s['host']}"

    # 1. Create remote workspace directory
    remote_dir = "~/unicred-worker"
    res = subprocess.run(ssh_base + [target, f"mkdir -p {remote_dir}/shaders {remote_dir}/scripts"], capture_output=True, text=True)
    if res.returncode != 0:
        print(f"  [!] Failed to reach server {s['host']}: {res.stderr.strip()}")
        return False

    # 2. Copy shaders and deploy script
    subprocess.run(scp_base + ["shaders/unicred_gpu.cu", "shaders/keccak_core.cuh", f"{target}:{remote_dir}/shaders/"], capture_output=True)
    subprocess.run(scp_base + ["scripts/deploy_box.sh", f"{target}:{remote_dir}/scripts/"], capture_output=True)
    subprocess.run(ssh_base + [target, f"chmod +x {remote_dir}/scripts/deploy_box.sh"], capture_output=True)

    # 3. Start reverse SSH tunnel in background: -R 9333:127.0.0.1:9333
    print(f"  [+] Establishing reverse SSH tunnel: remote {COORD_PORT} -> local {COORD_PORT}")
    tunnel_cmd = ssh_base + ["-N", "-R", f"{COORD_PORT}:127.0.0.1:{COORD_PORT}", target]
    tunnel_proc = subprocess.Popen(tunnel_cmd)

    time.sleep(1)

    # 4. Trigger deploy_box.sh on remote server
    deploy_cmd = f"cd {remote_dir} && COORD=127.0.0.1:{COORD_PORT} NAME=rig-{s['name']} bash scripts/deploy_box.sh"
    print(f"  [+] Starting remote CUDA build and miner...")
    res = subprocess.run(ssh_base + [target, deploy_cmd], capture_output=True, text=True)
    print(res.stdout.strip())

    return True

def stop_server(s):
    print(f"Stopping remote miners on {s['host']}...")
    ssh_base = ["ssh", "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=5", "-p", s['port']] + s['extra_args']
    target = f"{s['user']}@{s['host']}"
    subprocess.run(ssh_base + [target, "pkill -f unicred-gpu || true"], capture_output=True)

def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(0)

    action = sys.argv[1].lower()
    servers = get_servers()
    print(f"Loaded {len(servers)} server(s) from {SERVERS_FILE}.")

    if action == "start":
        print("Starting cluster deployment...")
        for s in servers:
            try:
                deploy_server(s)
            except Exception as e:
                print(f"Error deploying {s['host']}: {e}")

        print("\nAll servers deployed! Keeping SSH tunnels open.")
        print("Press Ctrl+C to close tunnels and stop.")
        try:
            while True:
                time.sleep(5)
        except KeyboardInterrupt:
            print("\nShutting down supervisor...")

    elif action == "stop":
        for s in servers:
            stop_server(s)
        # Kill local reverse ssh tunnels
        subprocess.run(["pkill", "-f", f"-R {COORD_PORT}:127.0.0.1:{COORD_PORT}"], capture_output=True)
        print("Done.")

    elif action == "status":
        for s in servers:
            ssh_base = ["ssh", "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=5", "-p", s['port']] + s['extra_args']
            target = f"{s['user']}@{s['host']}"
            res = subprocess.run(ssh_base + [target, "pgrep -a unicred-gpu || echo 'Not running'"], capture_output=True, text=True)
            print(f"[{s['host']}:{s['port']}] {res.stdout.strip()}")
    else:
        print(f"Unknown action: {action}")
        print(__doc__)

if __name__ == "__main__":
    main()
