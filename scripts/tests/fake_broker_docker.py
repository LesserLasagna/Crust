"""Shared fake-Docker broker lifecycle state machine for readiness and worker tests."""

import json
import os
import pathlib
import sys
import uuid


def load_map(path):
    return json.loads(path.read_text()) if path.exists() else {}


def save_map(path, data):
    path.write_text(json.dumps(data))


def label_of(argv):
    for i, arg in enumerate(argv):
        if arg == "--label" and i + 1 < len(argv) and argv[i + 1].startswith("crust.factory.run="):
            return argv[i + 1]
    return ""


def filter_label(argv):
    flt = argv[argv.index("--filter") + 1] if "--filter" in argv else ""
    return flt[6:] if flt.startswith("label=") else ""



def handle_pki_mint(args):
    """Simulate pinned-image PKI minting into the bound /pki directory."""
    mounts = [args[i + 1] for i, a in enumerate(args) if a == "--mount"]
    pki_mount = next(m for m in mounts if "target=/pki" in m)
    pki = pathlib.Path(pki_mount.split("source=", 1)[1].split(",", 1)[0])
    (pki / "ca.pem").write_text("fake-ca-cert\n")
    (pki / "server.key").write_text("fake-server-key\n")
    (pki / "server.pem").write_text("fake-server-cert\n")
    return 0


def handle_network_create(root, args, fail=False):
    if fail:
        return 1
    nfile = root / "networks.json"
    nets = load_map(nfile)
    nid = uuid.uuid4().hex[:12]
    nets[nid] = {"name": args[-1], "label": label_of(args)}
    save_map(nfile, nets)
    print(nid)
    return 0


def handle_network_inspect(args, mode=""):
    target = args[-1]
    if target == "bridge":
        payload = [{"IPAM": {"Config": [{"Gateway": "172.17.0.1"}]}}]
    elif mode in ("not-internal", "broker-not-internal"):
        payload = [{"Internal": False, "EnableIPv6": False,
                    "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"},
                    "IPAM": {"Config": []}}]
    elif mode in ("host-exposed", "broker-host-exposed"):
        payload = [{"Internal": True, "EnableIPv6": False, "Options": {}, "IPAM": {"Config": []}}]
    elif mode in ("has-gateway", "broker-has-gateway"):
        payload = [{"Internal": True, "EnableIPv6": False,
                    "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"},
                    "IPAM": {"Config": [{"Gateway": "172.25.0.1"}]}}]
    else:
        payload = [{"Internal": True, "EnableIPv6": False,
                    "Options": {"com.docker.network.bridge.inhibit_ipv4": "true"},
                    "IPAM": {"Config": [{"Subnet": "172.30.0.0/16"}]}}]
    print(json.dumps(payload))
    return 0


def handle_network_ls(root, args):
    lbl = filter_label(args)
    for nid, info in load_map(root / "networks.json").items():
        if not lbl or info.get("label") == lbl:
            print(nid)
    return 0


def handle_network_connect(root, args):
    net_name, cname = args[-2], args[-1]
    cfile = root / "containers.json"
    ctrs = load_map(cfile)
    for info in ctrs.values():
        if info.get("name") == cname and net_name not in info["networks"]:
            info["networks"].append(net_name)
    save_map(cfile, ctrs)
    return 0


def handle_network_rm(root, args, fail=False):
    if fail:
        return 1
    target = args[2]
    nfile = root / "networks.json"
    nets = load_map(nfile)
    nid = target if target in nets else next((k for k, v in nets.items() if v["name"] == target), None)
    if nid is None:
        return 1
    net_name = nets[nid]["name"]
    if any(net_name in info.get("networks", []) for info in load_map(root / "containers.json").values()):
        sys.stderr.write("network has active endpoints\n")
        return 1
    del nets[nid]
    save_map(nfile, nets)
    return 0


def register_container(root, args):
    """Allocate a 12-char container ID and persist name, ownership label, and network attachments."""
    cname = args[args.index("--name") + 1] if "--name" in args else ""
    networks = [args[i + 1] for i, a in enumerate(args) if a == "--network" and i + 1 < len(args)]
    cfile = root / "containers.json"
    ctrs = load_map(cfile)
    cid = uuid.uuid4().hex[:12]
    ctrs[cid] = {"name": cname, "label": label_of(args), "networks": networks}
    save_map(cfile, ctrs)
    return cid


def handle_broker_create(root, args, fail=False):
    mounts = {}
    for i, a in enumerate(args):
        if a == "--mount" and i + 1 < len(args):
            parts = dict(kv.split("=", 1) for kv in args[i + 1].split(",") if "=" in kv)
            if "target" in parts and "source" in parts:
                mounts[parts["target"]] = parts["source"]
    ready_file = ""
    for i, a in enumerate(args):
        if a == "--env" and i + 1 < len(args) and args[i + 1].startswith("BROKER_READY_FILE="):
            ready_file = args[i + 1].split("=", 1)[1]
    cname = args[args.index("--name") + 1]
    (root / f"broker-state-{cname}.json").write_text(
        json.dumps({"mounts": mounts, "ready_file": ready_file})
    )
    if fail:
        return 1
    print(register_container(root, args))
    return 0


def handle_broker_start(root, args, fail=False):
    if fail:
        return 1
    state_file = root / f"broker-state-{args[1]}.json"
    if not state_file.exists():
        return 1
    state = json.loads(state_file.read_text())
    ready_file = state.get("ready_file", "")
    if not ready_file:
        return 1
    for target, source in state.get("mounts", {}).items():
        prefix = target.rstrip("/") + "/"
        if ready_file.startswith(prefix):
            rel = ready_file[len(prefix):]
            (pathlib.Path(source) / rel).write_text("ready\n")
            return 0
    return 1


def handle_broker_inspect(root, args, fail=False):
    if fail:
        return 1
    target = args[-1] if args else ""
    ctrs = load_map(root / "containers.json")
    found = target in ctrs or any(info.get("name") == target for info in ctrs.values())
    if not found:
        return 1
    print("172.17.0.99")
    return 0


def filter_values(argv, prefix):
    values = []
    for i, arg in enumerate(argv):
        if arg == "--filter" and i + 1 < len(argv) and argv[i + 1].startswith(prefix):
            values.append(argv[i + 1][len(prefix):])
    return values


def list_containers(root, args):
    labels = filter_values(args, "label=")
    volumes = filter_values(args, "volume=")
    statuses = filter_values(args, "status=")
    fmt = args[args.index("--format") + 1] if "--format" in args else ""
    no_trunc = "--no-trunc" in args
    out = []
    for cid, info in load_map(root / "containers.json").items():
        if labels and info.get("label") not in labels:
            continue
        if volumes and not all(v in info.get("volumes", []) for v in volumes):
            continue
        if statuses and info.get("status", "running") not in statuses:
            continue
        shown_id = cid if no_trunc else cid[:12]
        if fmt == "{{.ID}}\t{{.Names}}":
            out.append(f"{shown_id}\t{info.get('name', '')}")
        else:
            out.append(shown_id)
    return out


def _volume_entries(name, meta):
    """Expand a volumes.json entry into one or more Docker volume records."""
    if isinstance(meta, dict) and "scopes" in meta:
        return [
            {
                "Name": name,
                "Scope": scope,
                "Availability": "active" if scope != "local" else "N/A",
                "Driver": "local" if scope == "local" else "csi",
            }
            for scope in meta["scopes"]
        ]
    scope = meta.get("scope", "local") if isinstance(meta, dict) else "local"
    availability = meta.get("availability", "active" if scope != "local" else "N/A") if isinstance(meta, dict) else "N/A"
    return [{
        "Name": name,
        "Scope": scope,
        "Availability": availability,
        "Driver": "local" if scope == "local" else "csi",
    }]


def handle_volume_ls(root, args):
    json_mode = "--format" in args and args[args.index("--format") + 1] == "{{json .}}"
    vols = load_map(root / "volumes.json")
    for name in sorted(vols):
        for record in _volume_entries(name, vols[name]):
            if json_mode:
                print(json.dumps(record))
            else:
                print(record["Name"])
    return 0


def handle_volume_rm(root, args, fail=False):
    import time
    if fail:
        return 1
    forced = "--force" in args or "-f" in args
    targets = [a for a in args[2:] if not a.startswith("-")]
    with (root / "volume-rm-calls.jsonl").open("a") as stream:
        stream.write(json.dumps({"args": args, "forced": forced, "targets": targets}) + "\n")
    pause_cfg = root / "volume-rm-pause.json"
    if pause_cfg.exists():
        cfg = json.loads(pause_cfg.read_text())
        if cfg.get("target") in targets:
            ready_path = root / cfg["ready"]
            pending = root / f"{cfg['ready']}.tmp"
            pending.write_text(str(os.getpid()))
            pending.replace(ready_path)
            deadline = time.monotonic() + float(cfg.get("timeout", 10.0))
            while time.monotonic() < deadline:
                if cfg.get("abort") and (root / cfg["abort"]).exists():
                    return 0
                if cfg.get("release") and (root / cfg["release"]).exists():
                    break
                time.sleep(0.02)
    vfile = root / "volumes.json"
    vols = load_map(vfile)
    fail_targets = set(load_map(root / "volume-rm-fail.json").get("fail", []))
    in_use = {vol for info in load_map(root / "containers.json").values() for vol in info.get("volumes", [])}
    exit_code = 0
    for target in targets:
        if target in fail_targets:
            sys.stderr.write(f"Error response from daemon: remove {target}: volume is in use\n")
            exit_code = 1
            continue
        if target not in vols:
            if not forced:
                sys.stderr.write(f"Error response from daemon: get {target}: no such volume\n")
                exit_code = 1
            continue
        if target in in_use and not forced:
            sys.stderr.write(f"Error response from daemon: remove {target}: volume is in use\n")
            exit_code = 1
            continue
        meta = vols[target]
        if isinstance(meta, dict) and "scopes" in meta:
            if forced:
                del vols[target]
            elif "local" in meta["scopes"]:
                remaining = [s for s in meta["scopes"] if s != "local"]
                if remaining:
                    vols[target] = {**meta, "scopes": remaining}
                else:
                    del vols[target]
            else:
                # Model real Docker's fallback: without a local volume, `volume rm` deletes the cluster copy.
                del vols[target]
        else:
            del vols[target]
        print(target)
    save_map(vfile, vols)
    return exit_code


def remove_containers(root, args, fail=False):
    if fail:
        return 1
    forced = "--force" in args or "-f" in args
    targets = [a for a in args[1:] if not a.startswith("-")]
    cfile = root / "containers.json"
    ctrs = load_map(cfile)
    exit_code = 0
    # Match Docker's resolution order: exact container name before ID/prefix match.
    for target in targets:
        match_cid = next((cid for cid, info in ctrs.items() if info.get("name") == target), None)
        if match_cid is None:
            match_cid = next((cid for cid in ctrs if cid == target or cid.startswith(target)), None)
        if match_cid is None:
            continue
        if not forced and ctrs[match_cid].get("status", "running") == "running":
            sys.stderr.write(f"cannot remove running container {match_cid}\n")
            exit_code = 1
            continue
        del ctrs[match_cid]
    save_map(cfile, ctrs)
    return exit_code
