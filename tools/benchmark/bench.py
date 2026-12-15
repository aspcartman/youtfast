"""Measure a desktop YouTube client on Hyprland. See docs/benchmarks.md.

Usage: bench.py <label> <settle-seconds> <sample-seconds> [--shot PNG] -- <command...>

Expects a window rule that places the client full screen on a headless
output named YTSHOT, so measurements and captures never use the real screen.
Reports time until the first window maps, PSS of the whole process tree and
the tree's average CPU use (100 = one core) while sampling. Samples per-PID
CPU deltas periodically so exiting or newly spawned child processes are
accounted for accurately. Run each client with a fresh profile and signed out.
"""
import json
import os
import subprocess
import sys
import time

TICK = os.sysconf("SC_CLK_TCK")


def tree(root):
    children = {}
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            try:
                with open(f"/proc/{entry}/stat") as handle:
                    ppid = int(handle.read().rsplit(")", 1)[1].split()[1])
                children.setdefault(ppid, []).append(int(entry))
            except (OSError, ValueError, IndexError):
                pass
    found, stack = [], [root]
    while stack:
        pid = stack.pop()
        found.append(pid)
        stack.extend(children.get(pid, []))
    return found


def pss_kib(pids):
    total = 0
    for pid in pids:
        try:
            with open(f"/proc/{pid}/smaps_rollup") as handle:
                for line in handle:
                    if line.startswith("Pss:"):
                        total += int(line.split()[1])
        except OSError:
            pass
    return total


def pid_cpu_ticks(pid):
    try:
        with open(f"/proc/{pid}/stat") as handle:
            fields = handle.read().rsplit(")", 1)[1].split()
        return int(fields[11]) + int(fields[12])
    except (OSError, ValueError, IndexError):
        return None


def sample_cpu_proc(root, sample):
    """Sample per-PID CPU deltas periodically so exited children are not lost."""
    seen = {}
    for pid in tree(root):
        ticks = pid_cpu_ticks(pid)
        if ticks is not None:
            seen[pid] = ticks
    total_delta = 0
    start = time.monotonic()
    deadline = start + sample
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        time.sleep(min(0.25, remaining))
        for pid in tree(root):
            ticks = pid_cpu_ticks(pid)
            if ticks is None:
                continue
            prev = seen.get(pid)
            if prev is None:
                # Newly spawned child during the window: count its ticks so far.
                total_delta += ticks
            elif ticks >= prev:
                total_delta += ticks - prev
            seen[pid] = ticks
    elapsed = time.monotonic() - start
    return total_delta / TICK / elapsed * 100


def window_for(pids):
    for client in json.loads(subprocess.check_output(["hyprctl", "clients", "-j"])):
        if client["pid"] in pids and client["mapped"]:
            return client
    return None


def main():
    label, settle, sample = sys.argv[1], float(sys.argv[2]), float(sys.argv[3])
    rest = sys.argv[4:]
    shot = None
    if rest[0] == "--shot":
        shot, rest = rest[1], rest[2:]
    command = rest[rest.index("--") + 1:]

    started = time.monotonic()
    process = subprocess.Popen(
        command,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    )
    window_s = None
    try:
        client = None
        while time.monotonic() - started < 30:
            client = window_for(set(tree(process.pid)))
            if client:
                window_s = time.monotonic() - started
                break
            time.sleep(0.01)
        if client is None:
            raise SystemExit(f"{label}: no window")

        time.sleep(settle)
        cpu = sample_cpu_proc(process.pid, sample)
        pids = tree(process.pid)
        pss = pss_kib(pids)
        client = window_for(set(pids))
        if shot:
            subprocess.run(["grim", "-o", "YTSHOT", shot], check=True)
        print(json.dumps({
            "label": label,
            "window_s": round(window_s, 3),
            "pss_mib": round(pss / 1024, 1),
            "cpu_pct": round(cpu, 1),
            "processes": len(pids),
            "size": client and client["size"],
            "fullscreen": client and client["fullscreen"],
            "monitor": client and client["monitor"],
        }))
    finally:
        # Only the main process first: signalling every Chromium child at once
        # makes them trap and dump core.
        process.terminate()
        try:
            process.wait(15)
            time.sleep(2)
        except subprocess.TimeoutExpired:
            pass
        try:
            os.killpg(process.pid, 9)
        except ProcessLookupError:
            pass


if __name__ == "__main__":
    main()
