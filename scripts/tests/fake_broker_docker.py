"""Shared fake-Docker broker lifecycle state machine for readiness and worker tests."""

import json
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


def list_containers(root, args):
    lbl = filter_label(args)
    return [cid for cid, info in load_map(root / "containers.json").items()
            if not lbl or info.get("label") == lbl]


def remove_containers(root, args, fail=False):
    if fail:
        return 1
    targets = [a for a in args[1:] if not a.startswith("-")]
    cfile = root / "containers.json"
    ctrs = load_map(cfile)
    for cid in list(ctrs):
        if cid in targets or ctrs[cid].get("name") in targets:
            del ctrs[cid]
    save_map(cfile, ctrs)
    return 0
