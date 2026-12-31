"""Readiness behavior through its non-mutating public CLI."""

import base64
import json
import re
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import sys
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from factorylib.readiness import ATOMIC_DESTINATION_QUERY  # noqa: E402


class FactoryReadinessTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.tree = Path(self.temp.name)
        shutil.copytree(ROOT / "factory", self.tree / "factory")
        shutil.copytree(ROOT / ".devcontainer", self.tree / ".devcontainer")
        shutil.copy(ROOT / ".kit-image-digest", self.tree)
        self.bin = self.tree / "bin"
        self.bin.mkdir()
        for name in ("git", "gh", "docker", "jq", "droid", "openspec"):
            script = self.bin / name
            script.write_text("#!/bin/sh\nexit 99\n")
            script.chmod(0o755)
        self.write_fake_docker()
        preflight = self.bin / "preflight"
        preflight.write_text("#!/bin/sh\nprintf 'preflight: ready\\n'\n")
        preflight.chmod(0o755)
        self.env = {**os.environ, "PATH": f"{self.bin}:{os.environ['PATH']}",
                    "FACTORY_DOCKER_BIN": str(self.bin / "docker"),
                    "FACTORY_PREFLIGHT_CMD": str(preflight),
                    "FACTORY_OPENSPEC_BIN": str(self.bin / "openspec")}

    def write_fake_docker(self, calls_path=None, allow_image_inspect=False, smoke_output=None, smoke_fail=False):
        script = self.bin / "docker"
        script.write_text(f"""#!/usr/bin/env python3
import pathlib, sys
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
import fake_broker_docker as fb
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
calls = {str(calls_path) if calls_path else ''!r}
if calls:
    with open(calls, 'a') as stream:
        stream.write('\\n'.join(args) + '\\n--\\n')
if args[:2] == ['--context', 'default']:
    args = args[2:]
mode = (root/'broker-mode').read_text().strip() if (root/'broker-mode').exists() else ''
if args[:2] == ['image', 'inspect'] and {bool(allow_image_inspect)!r}:
    sys.exit(0)
if '--mount' in args and any('target=/pki' in a for a in args):
    sys.exit(fb.handle_pki_mint(args))
if args[:2] == ['network', 'create']:
    sys.exit(fb.handle_network_create(root, args, fail=(mode == 'net-fail')))
if args[:2] == ['network', 'inspect']:
    sys.exit(fb.handle_network_inspect(args, mode=mode))
if args[:2] == ['network', 'ls']:
    sys.exit(fb.handle_network_ls(root, args))
if args[:2] == ['network', 'connect']:
    sys.exit(fb.handle_network_connect(root, args))
if args[:2] == ['network', 'rm']:
    sys.exit(fb.handle_network_rm(root, args, fail=(mode == 'net-rm-fail')))
if args and args[0] == 'create':
    sys.exit(fb.handle_broker_create(root, args, fail=(mode == 'create-fail')))
if args and args[0] == 'start':
    sys.exit(fb.handle_broker_start(root, args, fail=(mode == 'start-fail')))
if args[:2] == ['volume', 'ls']:
    sys.exit(fb.handle_volume_ls(root, args))
if args[:2] == ['volume', 'rm']:
    sys.exit(fb.handle_volume_rm(root, args))
if args and args[0] == 'inspect':
    sys.exit(fb.handle_broker_inspect(root, args, fail=(mode == 'inspect-fail')))
if args[:1] == ['ps']:
    for cid in fb.list_containers(root, args):
        print(cid)
    sys.exit(0)
if args[:1] == ['rm']:
    sys.exit(fb.remove_containers(root, args))
if '--name' in args and args[args.index('--name')+1].startswith('crust-factory-egress-target-'):
    if mode == 'target-fail':
        sys.exit(7)
    print(fb.register_container(root, args))
    sys.exit(0)
if '--name' in args and args[args.index('--name')+1].startswith('crust-factory-egress-control-'):
    cname = args[args.index('--name')+1]
    if mode == 'control-fail' or (mode == 'post-control-fail' and '-post-' in cname):
        sys.exit(6)
    print('egress-control: ok')
    sys.exit(0)
if '--name' in args and args[args.index('--name')+1].startswith('crust-factory-broker-probe-'):
    if mode == 'probe-fail':
        sys.exit(5)
    print('broker-isolation: ok')
    sys.exit(0)
if '--entrypoint' in args and args[args.index('--entrypoint')+1] == '/opt/droid':
    sys.exit(0)
if 'FACTORY_API_KEY' in args and {smoke_output is not None!r}:
    print({smoke_output or ''!r})
    sys.exit(1 if {bool(smoke_fail)!r} else 0)
sys.exit(99)
""")
        script.chmod(0o755)

    def readiness(self, *args, human=False):
        return subprocess.run(
            ["python3", "-B", str(ROOT / "scripts/factory-readiness"),
             "--tree", str(self.tree), *([] if human else ["--json"]), *args],
            env=self.env, capture_output=True, text=True, timeout=15,
        )

    def assert_ready(self, result):
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        report = json.loads(result.stdout)
        self.assertTrue(report["ready"], report)
        return {check["id"]: check for check in report["checks"]}

    def blockers(self, result):
        """Required checks that did not pass."""
        self.assertEqual(result.returncode, 1)
        return {check["id"] for check in json.loads(result.stdout)["checks"]
                if check["required"] and check["state"] != "passed"}

    def blocks_autonomy_when_worker_inference_isolation_fails_verification(self):
        self.env["FACTORY_API_KEY"] = "fk-secret-test-value"
        # Works even when host PATH has no openssl binary (mint_pki runs inside the pinned image).
        python_link = self.bin / "python3"
        if not python_link.exists():
            python_link.symlink_to(sys.executable)
        saved_path = self.env["PATH"]
        self.env["PATH"] = str(self.bin)
        calls_path = self.tree / "isolation-docker-calls.log"
        self.write_fake_docker(calls_path=calls_path)
        try:
            result = self.readiness("--offline")
            checks = self.assert_ready(result)
            self.assertEqual(checks["worker-inference-isolation"]["state"], "passed")
            self.assertTrue(checks["worker-inference-isolation"]["required"])
            self.assertNotIn("fk-secret-test-value", result.stdout + result.stderr)
            self.assertEqual(json.loads((self.bin / "containers.json").read_text()), {})
            self.assertEqual(json.loads((self.bin / "networks.json").read_text()), {})
            # Verify positive control (pre + post) and isolated worker probe target the exact same inspected endpoint on distinct networks.
            invocations = [
                block.splitlines()
                for block in calls_path.read_text().split("--\n")
                if block.strip()
            ]
            def flag_values(argv, flag):
                return [argv[i + 1] for i, item in enumerate(argv) if item == flag and i + 1 < len(argv)]
            controls = [
                argv for argv in invocations
                if any(n.startswith("crust-factory-egress-control-") for n in flag_values(argv, "--name"))
            ]
            probes = [
                argv for argv in invocations
                if any(n.startswith("crust-factory-broker-probe-") for n in flag_values(argv, "--name"))
            ]
            self.assertEqual(len(controls), 2)
            self.assertEqual(len(probes), 1)
            expected_endpoint = "PROBE_EGRESS_TARGET=172.17.0.99:18080"
            for ctrl in controls:
                self.assertIn(expected_endpoint, flag_values(ctrl, "--env"))
                ctrl_nets = flag_values(ctrl, "--network")
                self.assertEqual(len(ctrl_nets), 1)
                self.assertTrue(ctrl_nets[0].startswith("crust-factory-egress-net-"), ctrl_nets)
            probe = probes[0]
            self.assertIn(expected_endpoint, flag_values(probe, "--env"))
            probe_nets = flag_values(probe, "--network")
            self.assertEqual(len(probe_nets), 1)
            self.assertTrue(probe_nets[0].startswith("crust-factory-net-"), probe_nets)
            self.assertNotEqual(probe_nets[0], flag_values(controls[0], "--network")[0])
            for mode in ("net-fail", "not-internal", "host-exposed", "has-gateway",
                         "create-fail", "start-fail", "target-fail", "inspect-fail",
                         "control-fail", "post-control-fail", "probe-fail", "net-rm-fail"):
                with self.subTest(mode=mode):
                    (self.bin / "broker-mode").write_text(mode)
                    failed = self.readiness("--offline")
                    self.assertEqual(self.blockers(failed), {"worker-inference-isolation"})
                    self.assertNotIn("fk-secret-test-value", failed.stdout + failed.stderr)
            (self.bin / "broker-mode").unlink()
        finally:
            self.env["PATH"] = saved_path

    def factory_volumes(self, *args):
        return subprocess.run(
            ["python3", "-B", str(ROOT / "scripts/factory-volumes"), *args],
            env=self.env, capture_output=True, text=True, timeout=15,
        )

    def reports_and_cleans_only_unused_per_run_factory_volumes(self):
        from factorylib.quality import FACTORY_VOLUME_PATTERN, volume_names
        owner_a = "a" * 32
        owner_b = "b" * 32
        owner_used = "c" * 32
        owner_cluster = "d" * 32
        owner_shared = "e" * 32
        for generated in volume_names(owner_a):
            self.assertIsNotNone(FACTORY_VOLUME_PATTERN.fullmatch(generated))
        for invalid in ("crust-factory-scratch", "crust-factory-target-short",
                        f"crust-factory-other-{owner_a}", f"crust-factory-target-{owner_a.upper()}"):
            self.assertIsNone(FACTORY_VOLUME_PATTERN.fullmatch(invalid))
        orphan_a = f"crust-factory-target-{owner_a}"
        sibling_a = f"crust-factory-cargo-{owner_a}"
        orphan_b = f"crust-factory-cargo-{owner_b}"
        used = f"crust-factory-cargo-{owner_used}"
        cluster_only = f"crust-factory-target-{owner_cluster}"
        shared_name = f"crust-factory-cargo-{owner_shared}"
        (self.bin / "volumes.json").write_text(json.dumps({
            orphan_a: {},
            sibling_a: {},
            orphan_b: {},
            used: {},
            cluster_only: {"scope": "global", "availability": "active"},
            shared_name: {"scopes": ["local", "global"]},
            "crust-factory-scratch": {},
            "crust-factory-target-short": {},
        }))
        (self.bin / "containers.json").write_text(json.dumps({
            "c" * 12: {"name": "user", "label": "", "networks": [], "volumes": [used]},
            "d" * 12: {"name": "live-a", "label": "", "networks": [], "volumes": [sibling_a]},
        }))
        result = self.readiness("--offline")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["orphaned-volumes"]["state"], "blocked", result.stdout)
        self.assertTrue(checks["orphaned-volumes"]["required"])
        evidence = checks["orphaned-volumes"]["evidence"]
        remediation = checks["orphaned-volumes"]["remediation"]
        for expected in (orphan_a, orphan_b, shared_name):
            self.assertIn(expected, evidence)
        for excluded in (sibling_a, used, cluster_only, "crust-factory-scratch", "crust-factory-target-short"):
            self.assertNotIn(excluded, evidence)
        expected_cmd = (
            "scripts/factory-volumes cleanup "
            + " ".join(sorted((orphan_a, orphan_b, shared_name)))
        )
        self.assertIn(expected_cmd, remediation)
        self.assertNotIn(sibling_a, remediation)

        # Invalid owner or non-factory volume selections are rejected without mutating volumes.
        bad_owner = self.factory_volumes("cleanup", "--owner", "not-hex")
        self.assertEqual(bad_owner.returncode, 1)
        bad_vol = self.factory_volumes("cleanup", "crust-factory-scratch")
        self.assertEqual(bad_vol.returncode, 1)

        # Combining --owner and exact volume intersects both restrictions:
        # mismatched owner/name selects nothing, and matching owner + cargo preserves target sibling.
        (self.bin / "containers.json").write_text(json.dumps(
            {"c" * 12: {"name": "user", "label": "", "networks": [], "volumes": [used]}}))
        mismatch = self.factory_volumes("cleanup", "--owner", owner_b, orphan_a)
        self.assertEqual(mismatch.returncode, 0, mismatch.stdout + mismatch.stderr)
        self.assertIn("no unused", mismatch.stdout)
        narrow = self.factory_volumes("cleanup", "--owner", owner_a, sibling_a)
        self.assertEqual(narrow.returncode, 0, narrow.stdout + narrow.stderr)
        self.assertEqual(narrow.stdout.strip(), f"removed {sibling_a}")
        vols = json.loads((self.bin / "volumes.json").read_text())
        self.assertNotIn(sibling_a, vols)
        self.assertIn(orphan_a, vols)

        # Even if sibling_a becomes unused again after reporting, executing the emitted
        # exact-name remediation deletes only purely local reported volumes, preserves
        # sibling_a, and refuses to call `volume rm` on shared_name while a same-named
        # Swarm cluster volume exists (preventing fall-through deletion under races).
        vols[sibling_a] = {}
        (self.bin / "volumes.json").write_text(json.dumps(vols))
        emitted_targets = sorted((orphan_a, orphan_b, shared_name))
        clean_emitted = self.factory_volumes("cleanup", *emitted_targets)
        self.assertEqual(clean_emitted.returncode, 1, clean_emitted.stdout + clean_emitted.stderr)
        self.assertIn(shared_name, clean_emitted.stderr)
        vols = json.loads((self.bin / "volumes.json").read_text())
        self.assertNotIn(orphan_a, vols)
        self.assertNotIn(orphan_b, vols)
        self.assertIn(sibling_a, vols)
        self.assertEqual(vols[shared_name]["scopes"], ["local", "global"])
        self.assertIn(cluster_only, vols)

        # A second cleanup targeting shared_name also fails closed and preserves the cluster copy.
        second_shared = self.factory_volumes("cleanup", shared_name)
        self.assertEqual(second_shared.returncode, 1, second_shared.stdout + second_shared.stderr)
        vols = json.loads((self.bin / "volumes.json").read_text())
        self.assertEqual(vols[shared_name]["scopes"], ["local", "global"])

        # Owner-scoped cleanup removes sibling_a cleanly.
        clean_sibling = self.factory_volumes("cleanup", "--owner", owner_a)
        self.assertEqual(clean_sibling.returncode, 0, clean_sibling.stdout + clean_sibling.stderr)
        self.assertEqual(clean_sibling.stdout.strip(), f"removed {sibling_a}")

        # Only cluster, colliding, in-use, and unrecognized volumes survive; every rm omitted --force
        # and never attempted `docker volume rm` against the Swarm-colliding shared_name.
        remaining = json.loads((self.bin / "volumes.json").read_text())
        self.assertEqual(
            sorted(remaining),
            sorted(["crust-factory-scratch", "crust-factory-target-short", used, cluster_only, shared_name]),
        )
        rm_calls = [json.loads(line) for line in (self.bin / "volume-rm-calls.jsonl").read_text().splitlines()]
        self.assertTrue(rm_calls)
        self.assertTrue(all(not call["forced"] for call in rm_calls), rm_calls)
        self.assertTrue(all(shared_name not in call["targets"] for call in rm_calls), rm_calls)
        # Once the colliding local volume is resolved, only the global cluster copy remains and readiness passes.
        remaining[shared_name] = {"scopes": ["global"]}
        (self.bin / "volumes.json").write_text(json.dumps(remaining))
        self.assert_ready(self.readiness("--offline"))

    def reports_unused_volumes_without_mutation_and_skips_empty_cleanup(self):
        orphan1 = "crust-factory-cargo-" + "1" * 32
        orphan2 = "crust-factory-target-" + "2" * 32
        (self.bin / "volumes.json").write_text(json.dumps({orphan1: {}, orphan2: {}}))
        listing = self.factory_volumes("list")
        self.assertEqual(listing.returncode, 0, listing.stdout + listing.stderr)
        self.assertEqual(listing.stdout.split(), [orphan1, orphan2])
        filtered = self.factory_volumes("list", "--owner", "1" * 32)
        self.assertEqual(filtered.returncode, 0, filtered.stdout + filtered.stderr)
        self.assertEqual(filtered.stdout.split(), [orphan1])
        self.assertEqual(json.loads((self.bin / "volumes.json").read_text()), {orphan1: {}, orphan2: {}})

        # Partial failure reports confirmed deletions on stdout, failed volume on stderr, and exits nonzero.
        (self.bin / "volume-rm-fail.json").write_text(json.dumps({"fail": [orphan2]}))
        partial = self.factory_volumes("cleanup")
        self.assertEqual(partial.returncode, 1)
        self.assertIn(f"removed {orphan1}", partial.stdout)
        self.assertIn(orphan2, partial.stderr)
        self.assertEqual(json.loads((self.bin / "volumes.json").read_text()), {orphan2: {}})

        # Clear failure condition, clean remaining volume, then confirm repeated cleanup is a no-op.
        (self.bin / "volume-rm-fail.json").unlink()
        final = self.factory_volumes("cleanup")
        self.assertEqual(final.returncode, 0, final.stdout + final.stderr)
        self.assertIn(orphan2, final.stdout)
        empty = self.factory_volumes("cleanup")
        self.assertEqual(empty.returncode, 0, empty.stdout + empty.stderr)
        self.assertIn("no unused", empty.stdout)
        self.assertEqual(json.loads((self.bin / "volumes.json").read_text()), {})

    def reports_sigterm_stops_factory_volume_cleanup_without_starting_next_removal(self):
        vol1 = "crust-factory-cargo-" + "3" * 32
        vol2 = "crust-factory-target-" + "4" * 32
        (self.bin / "volumes.json").write_text(json.dumps({vol1: {}, vol2: {}}))
        (self.bin / "volume-rm-pause.json").write_text(json.dumps({
            "target": vol1, "ready": "rm-ready.pid", "abort": "rm-abort", "timeout": 10.0,
        }))
        proc = subprocess.Popen(
            ["python3", "-B", str(ROOT / "scripts/factory-volumes"), "cleanup"],
            env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        child_pid = None
        verified_reaped = False
        try:
            ready = self.bin / "rm-ready.pid"
            deadline = time.monotonic() + 5.0
            while not ready.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue(ready.exists(), "docker volume rm did not reach paused state")
            child_pid = int(ready.read_text().strip())
            proc.send_signal(signal.SIGTERM)
            proc.communicate(timeout=5)
            self.assertEqual(proc.returncode, 128 + signal.SIGTERM)
            # Child Docker process was stopped and reaped by CLI cancellation (before any abort marker).
            kill_deadline = time.monotonic() + 2.0
            while time.monotonic() < kill_deadline:
                try:
                    os.kill(child_pid, 0)
                    time.sleep(0.02)
                except ProcessLookupError:
                    verified_reaped = True
                    break
            self.assertTrue(verified_reaped, "docker volume rm child remained alive after CLI SIGTERM")
        finally:
            if not verified_reaped:
                # Ownership-safe abort marker stops any detached fake Docker without signaling a raw PID.
                (self.bin / "rm-abort").write_text("1")
            if proc.poll() is None:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=5)
            if proc.stdout:
                proc.stdout.close()
            if proc.stderr:
                proc.stderr.close()
        calls = [json.loads(line) for line in (self.bin / "volume-rm-calls.jsonl").read_text().splitlines()]
        self.assertEqual([c["targets"] for c in calls], [[vol1]])
        self.assertIn(vol2, json.loads((self.bin / "volumes.json").read_text()))

    def uses_fetch_lease_so_cleanup_cannot_erase_live_run_cargo_cache(self):
        owner = "f" * 32
        cargo_vol = f"crust-factory-cargo-{owner}"
        target_vol = f"crust-factory-target-{owner}"
        docker = self.bin / "docker"
        docker.write_text(f"""#!/usr/bin/env python3
import json, os, pathlib, sys, time
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
import fake_broker_docker as fb
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
has_context = args[:2] == ['--context', 'default']
if has_context:
    args = args[2:]
if args[:2] == ['image', 'inspect']:
    if not has_context:
        sys.exit(98)
    sys.exit(0)
if args[:1] == ['compose']:
    if not has_context or '--env-file' not in args or args[args.index('--env-file') + 1] != '/dev/null':
        sys.exit(98)
    if 'config' in args and '--images' in args:
        print('ghcr.io/lesserlasagna/rust-devcontainer@sha256:test')
        sys.exit(0)
    if 'run' in args:
        run_idx = args.index('run')
        sub = args[run_idx + 1:]
        has_rm = '--rm' in sub
        name = sub[sub.index('--name') + 1] if '--name' in sub else f'ephemeral-{{os.getpid()}}'
        label = fb.label_of(sub)
        service = 'fetch' if 'fetch' in sub else 'gate'
        cargo = os.environ['RDC_CARGO_HOME_VOLUME']
        target = os.environ['RDC_GATE_TARGET_VOLUME']
        if service == 'fetch':
            vols = fb.load_map(root / 'volumes.json')
            vols[cargo] = {{'populated': True}}
            fb.save_map(root / 'volumes.json', vols)
            if not has_rm:
                ctrs = fb.load_map(root / 'containers.json')
                ctrs['a' * 12] = {{'name': name, 'label': label, 'networks': [], 'volumes': [cargo]}}
                fb.save_map(root / 'containers.json', ctrs)
            (root / 'fetch-exited').write_text('1')
            sys.exit(0)
        # Gate waits for the test to run concurrent orphan cleanup during the fetch-to-gate interval.
        deadline = time.monotonic() + 10.0
        while not (root / 'gate-go').exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        vols = fb.load_map(root / 'volumes.json')
        if not vols.get(cargo, {{}}).get('populated'):
            sys.stderr.write('cargo cache was erased before gate attached\\n')
            sys.exit(42)
        vols[target] = {{}}
        fb.save_map(root / 'volumes.json', vols)
        payload = sys.stdin.read()
        print(f'gate-attached-with-populated-cache:{{payload}}')
        sys.exit(0)
if args[:2] == ['volume', 'ls']:
    sys.exit(fb.handle_volume_ls(root, args))
if args[:2] == ['volume', 'rm']:
    sys.exit(fb.handle_volume_rm(root, args))
if args[:1] == ['ps']:
    for cid in fb.list_containers(root, args):
        print(cid)
    sys.exit(0)
if args[:2] == ['rm', '--force']:
    sys.exit(fb.remove_containers(root, args))
sys.exit(99)
""")
        docker.chmod(0o755)
        run_env = {
            **self.env,
            "FACTORY_DOCKER_BIN": str(docker),
            "RDC_OWNER": owner,
            "RDC_CARGO_HOME_VOLUME": cargo_vol,
            "RDC_GATE_TARGET_VOLUME": target_vol,
            "RDC_REPORTS": str(self.tree / "reports"),
            "COMPOSE_DISABLE_ENV_FILE": "1",
        }
        run_env.pop("RUST_DEVCONTAINER", None)
        proc = subprocess.Popen(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        try:
            deadline = time.monotonic() + 5.0
            while not (self.bin / "fetch-exited").exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue((self.bin / "fetch-exited").exists(), "fetch did not finish")
            # During the fetch-to-gate interval, orphan listing and cleanup must leave cargo_vol untouched.
            listing = self.factory_volumes("list")
            self.assertEqual(listing.returncode, 0, listing.stderr)
            self.assertNotIn(cargo_vol, listing.stdout.split())
            cleanup = self.factory_volumes("cleanup")
            self.assertEqual(cleanup.returncode, 0, cleanup.stdout + cleanup.stderr)
            self.assertIn("no unused", cleanup.stdout)
            vols = json.loads((self.bin / "volumes.json").read_text())
            self.assertTrue(vols.get(cargo_vol, {}).get("populated"))
            (self.bin / "gate-go").write_text("1")
            out, err = proc.communicate(input="caller-stdin-payload", timeout=10)
            self.assertEqual(proc.returncode, 0, out + err)
            self.assertIn("gate-attached-with-populated-cache:caller-stdin-payload", out)
            # EXIT trap removed the fetch lease container after gate completed.
            self.assertEqual(json.loads((self.bin / "containers.json").read_text()), {})
        finally:
            if proc.poll() is None:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=5)
            if proc.stdout:
                proc.stdout.close()
            if proc.stderr:
                proc.stderr.close()

    def uses_sigterm_forwarding_to_stop_owner_scoped_gate_and_release_lease(self):
        owner = "e" * 32
        cargo_vol = f"crust-factory-cargo-{owner}"
        target_vol = f"crust-factory-target-{owner}"
        docker = self.bin / "docker"
        docker.write_text(f"""#!/usr/bin/env python3
import os, pathlib, signal, subprocess, sys, time
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
import fake_broker_docker as fb
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
has_context = args[:2] == ['--context', 'default']
if has_context:
    args = args[2:]
if args[:2] == ['image', 'inspect']:
    if not has_context:
        sys.exit(98)
    sys.exit(0)
if args[:1] == ['compose']:
    if not has_context or '--env-file' not in args or args[args.index('--env-file') + 1] != '/dev/null':
        sys.exit(98)
    if 'config' in args and '--images' in args:
        print('ghcr.io/lesserlasagna/rust-devcontainer@sha256:test')
        sys.exit(0)
    if 'run' in args:
        run_idx = args.index('run')
        sub = args[run_idx + 1:]
        name = sub[sub.index('--name') + 1] if '--name' in sub else f'ephemeral-{{os.getpid()}}'
        label = fb.label_of(sub)
        service = 'fetch' if 'fetch' in sub else 'gate'
        if service == 'fetch':
            ctrs = fb.load_map(root / 'containers.json')
            ctrs['b' * 12] = {{'name': name, 'label': label, 'networks': [], 'volumes': [os.environ['RDC_CARGO_HOME_VOLUME']]}}
            fb.save_map(root / 'containers.json', ctrs)
            sys.exit(0)
        # Gate child simulates Docker CLI v27 spawning a Compose plugin child without forwarding
        # SIGTERM itself: both wrapper and plugin must receive process-group SIGTERM/SIGKILL.
        plugin = subprocess.Popen([
            sys.executable, '-c',
            f"import os, pathlib, signal, time\\n"
            f"root = pathlib.Path({str(self.bin)!r})\\n"
            f"def on_term(_n, _f):\\n"
            f"    t = root / 'plugin-term-seen.tmp'\\n"
            f"    t.write_text('1')\\n"
            f"    t.replace(root / 'plugin-term-seen')\\n"
            f"signal.signal(signal.SIGTERM, on_term)\\n"
            f"p = root / 'compose-plugin.pid.tmp'\\n"
            f"p.write_text(str(os.getpid()))\\n"
            f"p.replace(root / 'compose-plugin.pid')\\n"
            f"end = time.monotonic() + 15.0\\n"
            f"while time.monotonic() < end:\\n"
            f"    time.sleep(0.05)\\n"
        ])
        def on_term(_n, _f):
            t = root / 'term-seen.tmp'
            t.write_text('1')
            t.replace(root / 'term-seen')
        signal.signal(signal.SIGTERM, on_term)
        p = root / 'gate-child.pid.tmp'
        p.write_text(str(os.getpid()))
        p.replace(root / 'gate-child.pid')
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            time.sleep(0.05)
        plugin.terminate()
        plugin.wait(timeout=2)
        sys.exit(0)
if args[:1] == ['rm']:
    sys.exit(fb.remove_containers(root, args))
sys.exit(99)
""")
        docker.chmod(0o755)
        run_env = {
            **self.env,
            "RDC_OWNER": owner,
            "RDC_CARGO_HOME_VOLUME": cargo_vol,
            "RDC_GATE_TARGET_VOLUME": target_vol,
            "RDC_REPORTS": str(self.tree / "reports"),
            "COMPOSE_DISABLE_ENV_FILE": "1",
        }
        run_env.pop("RUST_DEVCONTAINER", None)
        proc = subprocess.Popen(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        gate_pid = None
        plugin_pid = None
        try:
            pid_file = self.bin / "gate-child.pid"
            plugin_pid_file = self.bin / "compose-plugin.pid"
            deadline = time.monotonic() + 5.0
            while (not pid_file.exists() or not plugin_pid_file.exists()) and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue(pid_file.exists(), "owner-scoped gate child did not start")
            self.assertTrue(plugin_pid_file.exists(), "compose plugin child did not start")
            gate_pid = int(pid_file.read_text().strip())
            plugin_pid = int(plugin_pid_file.read_text().strip())
            # 1st SIGTERM to launcher PID signals the child process group (both wrapper and Compose plugin).
            proc.send_signal(signal.SIGTERM)
            term_seen = self.bin / "term-seen"
            plugin_term_seen = self.bin / "plugin-term-seen"
            t_deadline = time.monotonic() + 5.0
            while (not term_seen.exists() or not plugin_term_seen.exists()) and time.monotonic() < t_deadline:
                time.sleep(0.02)
            self.assertTrue(term_seen.exists(), "gate child did not receive forwarded 1st SIGTERM")
            self.assertTrue(plugin_term_seen.exists(), "compose plugin did not receive process-group 1st SIGTERM")
            # 2nd SIGTERM to launcher PID escalates and stops both wrapper and Compose plugin before lease removal.
            proc.send_signal(signal.SIGTERM)
            proc.communicate(timeout=5)
            self.assertEqual(proc.returncode, 128 + signal.SIGTERM)
            for pid in (gate_pid, plugin_pid):
                stat_path = Path(f"/proc/{pid}/stat")
                kill_deadline = time.monotonic() + 2.0
                while time.monotonic() < kill_deadline:
                    if not stat_path.exists():
                        break
                    try:
                        if stat_path.read_text().rsplit(") ", 1)[1][0] == "Z":
                            break
                    except OSError:
                        break
                    time.sleep(0.02)
                stopped = not stat_path.exists()
                if not stopped:
                    try:
                        stopped = stat_path.read_text().rsplit(") ", 1)[1][0] == "Z"
                    except OSError:
                        stopped = True
                self.assertTrue(stopped, f"owned child {pid} is still running")
        finally:
            if proc.poll() is None:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=5)
            if proc.stdout:
                proc.stdout.close()
            if proc.stderr:
                proc.stderr.close()
        # Fetch lease container was removed during signal teardown.
        self.assertEqual(json.loads((self.bin / "containers.json").read_text()), {})

    def uses_explicit_owner_scoped_recovery_for_abandoned_fetch_leases(self):
        from factorylib.quality import remove_owned_containers
        owner_dead = "5" * 32
        owner_live = "6" * 32
        dead_cargo = f"crust-factory-cargo-{owner_dead}"
        live_cargo = f"crust-factory-cargo-{owner_live}"
        # remove_owned_containers reuses OWNER_HEX_PATTERN strictly.
        for bad in ("", "short", "5" * 31, "5" * 33, "A" * 32, "g" * 32):
            with self.assertRaisesRegex(ValueError, "invalid owned-container cleanup identity"):
                remove_owned_containers(str(self.bin / "docker"), bad, env=self.env)

        dead_cid = "1" * 64
        live_cid = "2" * 64
        running_cid = "3" * 64
        decoy_cid = "4" * 64
        (self.bin / "volumes.json").write_text(json.dumps({dead_cargo: {}, live_cargo: {}}))
        (self.bin / "containers.json").write_text(json.dumps({
            dead_cid: {
                "name": f"crust-fetch-lease-{owner_dead}-99999",
                "label": f"crust.factory.run={owner_dead}",
                "status": "exited",
                "networks": [],
                "volumes": [dead_cargo],
            },
            # Unrelated stopped container whose name equals the lease's 12-char short ID:
            # --no-trunc full-ID removal must target dead_cid, never decoy_cid.
            decoy_cid: {
                "name": dead_cid[:12],
                "label": "",
                "status": "exited",
                "networks": [],
                "volumes": [],
            },
            live_cid: {
                "name": f"crust-fetch-lease-{owner_live}-88888",
                "label": f"crust.factory.run={owner_live}",
                "status": "exited",
                "networks": [],
                "volumes": [live_cargo],
            },
            running_cid: {
                "name": f"crust-fetch-lease-{owner_dead}-77777",
                "label": f"crust.factory.run={owner_dead}",
                "status": "running",
                "networks": [],
                "volumes": [],
            },
        }))
        # Without --release-abandoned-lease, exited fetch leases protect live fetch-to-gate caches.
        plain = self.factory_volumes("cleanup", "--owner", owner_dead)
        self.assertEqual(plain.returncode, 0, plain.stdout + plain.stderr)
        self.assertIn("no unused", plain.stdout)
        self.assertIn(dead_cargo, json.loads((self.bin / "volumes.json").read_text()))

        # --release-abandoned-lease requires cleanup + --owner, and validates volume selectors BEFORE any mutation.
        missing_owner = self.factory_volumes("cleanup", "--release-abandoned-lease")
        self.assertEqual(missing_owner.returncode, 1)
        wrong_action = self.factory_volumes("list", "--owner", owner_dead, "--release-abandoned-lease")
        self.assertEqual(wrong_action.returncode, 1)
        bad_vol = self.factory_volumes("cleanup", "--owner", owner_dead, "--release-abandoned-lease", "crust-factory-scratch")
        self.assertEqual(bad_vol.returncode, 1)
        self.assertIn(dead_cid, json.loads((self.bin / "containers.json").read_text()))
        self.assertIn(dead_cargo, json.loads((self.bin / "volumes.json").read_text()))

        # Disjoint --owner and VOLUME selectors must intersect to empty without releasing any lease.
        disjoint = self.factory_volumes("cleanup", "--owner", owner_dead, "--release-abandoned-lease", live_cargo)
        self.assertEqual(disjoint.returncode, 0, disjoint.stdout + disjoint.stderr)
        self.assertIn("no unused", disjoint.stdout)
        self.assertIn(dead_cid, json.loads((self.bin / "containers.json").read_text()))
        self.assertIn(dead_cargo, json.loads((self.bin / "volumes.json").read_text()))

        # Explicit owner-scoped recovery releases only owner_dead's exited lease (by full 64-char ID)
        # and cleans dead_cargo, preserving decoy_cid, owner_live's lease/cache, and any running container.
        recovered = self.factory_volumes("cleanup", "--owner", owner_dead, "--release-abandoned-lease")
        self.assertEqual(recovered.returncode, 0, recovered.stdout + recovered.stderr)
        self.assertIn(f"released crust-fetch-lease-{owner_dead}-99999", recovered.stdout)
        self.assertIn(f"removed {dead_cargo}", recovered.stdout)
        vols = json.loads((self.bin / "volumes.json").read_text())
        self.assertNotIn(dead_cargo, vols)
        self.assertIn(live_cargo, vols)
        ctrs = json.loads((self.bin / "containers.json").read_text())
        self.assertNotIn(dead_cid, ctrs)
        self.assertIn(decoy_cid, ctrs)
        self.assertIn(live_cid, ctrs)
        self.assertIn(running_cid, ctrs)

    def uses_cancellation_aware_lease_removal_when_docker_rm_stalls(self):
        owner = "7" * 32
        cargo_vol = f"crust-factory-cargo-{owner}"
        target_vol = f"crust-factory-target-{owner}"
        docker = self.bin / "docker"
        docker.write_text(f"""#!/usr/bin/env python3
import os, pathlib, sys, time
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
has_context = args[:2] == ['--context', 'default']
if has_context:
    args = args[2:]
if args[:2] == ['image', 'inspect']:
    if not has_context:
        sys.exit(98)
    sys.exit(0)
if args[:1] == ['compose']:
    if not has_context or '--env-file' not in args or args[args.index('--env-file') + 1] != '/dev/null':
        sys.exit(98)
    if 'config' in args and '--images' in args:
        print('ghcr.io/lesserlasagna/rust-devcontainer@sha256:test')
        sys.exit(0)
    if 'run' in args:
        sys.exit(0)
if args[:2] == ['rm', '--force']:
    pid_file = root / 'rm-stalled.pid'
    pending = root / 'rm-stalled.pid.tmp'
    pending.write_text(str(os.getpid()))
    pending.replace(pid_file)
    time.sleep(30)
    sys.exit(0)
sys.exit(99)
""")
        docker.chmod(0o755)
        run_env = {
            **self.env,
            "RDC_OWNER": owner,
            "RDC_CARGO_HOME_VOLUME": cargo_vol,
            "RDC_GATE_TARGET_VOLUME": target_vol,
            "RDC_REPORTS": str(self.tree / "reports"),
            "COMPOSE_DISABLE_ENV_FILE": "1",
        }
        run_env.pop("RUST_DEVCONTAINER", None)
        proc = subprocess.Popen(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        rm_pid = None
        try:
            pid_file = self.bin / "rm-stalled.pid"
            deadline = time.monotonic() + 5.0
            while not pid_file.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue(pid_file.exists(), "lease removal subprocess did not stall as expected")
            rm_pid = int(pid_file.read_text().strip())
            # Repeated PID-directed SIGTERM terminates both the stalled docker rm and the launcher promptly,
            # reporting the retained lease and returning nonzero.
            proc.send_signal(signal.SIGTERM)
            time.sleep(0.05)
            proc.send_signal(signal.SIGTERM)
            _stdout, stderr = proc.communicate(timeout=5)
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("failed to remove fetch lease", stderr)
            self.assertIsNotNone(rm_pid)
            kill_deadline = time.monotonic() + 2.0
            while time.monotonic() < kill_deadline:
                try:
                    os.kill(rm_pid, 0)
                    time.sleep(0.02)
                except ProcessLookupError:
                    break
            with self.assertRaises(ProcessLookupError):
                os.kill(rm_pid, 0)
        finally:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            if proc.poll() is None:
                proc.wait(timeout=5)
            if proc.stdout:
                proc.stdout.close()
            if proc.stderr:
                proc.stderr.close()

        # Daemon rejection, removal timeout, and already-absent lease handling after successful gate.
        docker.write_text(f"""#!/usr/bin/env python3
import os, pathlib, sys, time
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
if args[:2] == ['--context', 'default']:
    args = args[2:]
else:
    sys.exit(98)
mode = (root / 'rm-mode').read_text().strip() if (root / 'rm-mode').exists() else ''
if args[:2] == ['image', 'inspect']:
    sys.exit(0)
if args[:1] == ['compose']:
    if '--env-file' not in args or args[args.index('--env-file') + 1] != '/dev/null':
        sys.exit(98)
    if 'config' in args and '--images' in args:
        print('ghcr.io/lesserlasagna/rust-devcontainer@sha256:test')
        sys.exit(0)
    if 'run' in args:
        if mode == 'nonowner-stall' and 'fetch' in args:
            p = root / 'nonowner-fetch.pid.tmp'
            p.write_text(str(os.getpid()))
            p.replace(root / 'nonowner-fetch.pid')
            time.sleep(30)
            sys.exit(0)
        if mode == 'gate-fail' and 'fetch' not in args:
            sys.exit(7)
        sys.exit(0)
if args[:2] == ['rm', '--force']:
    if mode == 'absent':
        sys.stderr.write(f"Error response from daemon: No such container: {{args[2]}}\\n")
        sys.exit(1)
    if mode in ('daemon-fail', 'gate-fail'):
        sys.stderr.write("Error response from daemon: permission denied\\n")
        sys.exit(1)
    if mode == 'timeout':
        time.sleep(30)
        sys.exit(0)
    sys.exit(0)
sys.exit(99)
""")
        docker.chmod(0o755)
        (self.bin / "rm-mode").write_text("absent")
        res_absent = subprocess.run(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, capture_output=True, text=True, timeout=10,
        )
        self.assertEqual(res_absent.returncode, 0, res_absent.stderr)

        (self.bin / "rm-mode").write_text("daemon-fail")
        res_fail = subprocess.run(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, capture_output=True, text=True, timeout=10,
        )
        self.assertNotEqual(res_fail.returncode, 0)
        self.assertIn("failed to remove fetch lease", res_fail.stderr)

        (self.bin / "rm-mode").write_text("gate-fail")
        res_gate_fail = subprocess.run(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, capture_output=True, text=True, timeout=10,
        )
        self.assertEqual(res_gate_fail.returncode, 7)
        self.assertIn("failed to remove fetch lease", res_gate_fail.stderr)

        # Removal timeout returns nonzero, reports the retained lease, and stops the stalled rm process.
        real_sleep = shutil.which("sleep")
        sleep_shim = self.bin / "sleep"
        sleep_shim.write_text(f"#!/bin/sh\nif [ \"$1\" = 15 ]; then exec {real_sleep} 0.2; fi\nexec {real_sleep} \"$@\"\n")
        sleep_shim.chmod(0o755)
        (self.bin / "rm-mode").write_text("timeout")
        to_proc = subprocess.Popen(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        try:
            _to_out, to_err = to_proc.communicate(timeout=10)
            self.assertNotEqual(to_proc.returncode, 0)
            self.assertIn("failed to remove fetch lease", to_err)
        finally:
            if to_proc.poll() is None:
                try:
                    os.killpg(to_proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                to_proc.wait(timeout=5)
            if to_proc.stdout:
                to_proc.stdout.close()
            if to_proc.stderr:
                to_proc.stderr.close()
            sleep_shim.unlink(missing_ok=True)

        # Non-owner stalled fetch terminates promptly on PID-directed SIGTERM (no deferred traps).
        nonowner_env = {k: v for k, v in run_env.items() if k != "RDC_OWNER"}
        (self.bin / "rm-mode").write_text("nonowner-stall")
        no_proc = subprocess.Popen(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=nonowner_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        try:
            npid = self.bin / "nonowner-fetch.pid"
            deadline = time.monotonic() + 5.0
            while not npid.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue(npid.exists(), "non-owner fetch did not start")
            no_proc.send_signal(signal.SIGTERM)
            no_proc.communicate(timeout=3)
            self.assertNotEqual(no_proc.returncode, 0)
        finally:
            try:
                os.killpg(no_proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            if no_proc.poll() is None:
                no_proc.wait(timeout=5)
            if no_proc.stdout:
                no_proc.stdout.close()
            if no_proc.stderr:
                no_proc.stderr.close()

    def uses_deferred_signal_delivery_when_sigterm_arrives_at_startup(self):
        owner = "8" * 32
        cargo_vol = f"crust-factory-cargo-{owner}"
        target_vol = f"crust-factory-target-{owner}"
        docker = self.bin / "docker"
        docker.write_text(f"""#!/usr/bin/env python3
import os, pathlib, signal, sys, time
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
has_context = args[:2] == ['--context', 'default']
if has_context:
    args = args[2:]
if args[:2] == ['image', 'inspect']:
    if not has_context:
        sys.exit(98)
    sys.exit(0)
if args[:1] == ['compose']:
    if not has_context or '--env-file' not in args or args[args.index('--env-file') + 1] != '/dev/null':
        sys.exit(98)
    if 'config' in args and '--images' in args:
        print('ghcr.io/lesserlasagna/rust-devcontainer@sha256:test')
        sys.exit(0)
    if 'run' in args and 'fetch' in args:
        (root / 'fetch-done').write_text('1')
        sys.exit(0)
    if 'run' in args:
        def on_term(_signum, _frame):
            with (root / 'events.log').open('a') as f:
                f.write('child-terminated\\n')
            sys.exit(143)
        signal.signal(signal.SIGTERM, on_term)
        pid_file = root / 'child.pid'
        pending = root / 'child.pid.tmp'
        pending.write_text(str(os.getpid()))
        pending.replace(pid_file)
        time.sleep(30)
        sys.exit(0)
if args[:2] == ['rm', '--force']:
    with (root / 'events.log').open('a') as f:
        f.write('lease-removed\\n')
    sys.exit(0)
sys.exit(99)
""")
        docker.chmod(0o755)
        # Inject SIGTERM from the parent shell's DEBUG trap immediately before `active_child=$!`
        # so the test deterministically hits the startup-to-registration interval without adding
        # any test-only hook to scripts/in-container.
        bash_env = self.bin / "inject-startup-sigterm.sh"
        bash_env.write_text(f"""set -T
_test_inject_startup_sigterm() {{
  if [ "${{BASH_COMMAND:-}}" = 'active_child=$!' ] && [ -f "{self.bin}/fetch-done" ] && [ ! -f "{self.bin}/injected" ]; then
    : > "{self.bin}/injected"
    local i=0
    while [ ! -f "{self.bin}/child.pid" ] && [ "$i" -lt 250 ]; do
      sleep 0.02
      i=$((i + 1))
    done
    kill -s TERM "$$"
  fi
}}
trap _test_inject_startup_sigterm DEBUG
""")
        run_env = {
            **self.env,
            "BASH_ENV": str(bash_env),
            "RDC_OWNER": owner,
            "RDC_CARGO_HOME_VOLUME": cargo_vol,
            "RDC_GATE_TARGET_VOLUME": target_vol,
            "RDC_REPORTS": str(self.tree / "reports"),
            "COMPOSE_DISABLE_ENV_FILE": "1",
        }
        run_env.pop("RUST_DEVCONTAINER", None)
        proc = subprocess.Popen(
            [str(ROOT / "scripts/in-container"), "--tree", str(self.tree), "true"],
            env=run_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        out = err = ""
        try:
            out, err = proc.communicate(timeout=15)
            self.assertTrue((self.bin / "injected").exists(), "DEBUG trap did not fire before active_child=$!")
            self.assertEqual(proc.returncode, 143, out + err)
            events = (self.bin / "events.log").read_text().splitlines()
            self.assertEqual(events, ["child-terminated", "lease-removed"])
            child_pid = int((self.bin / "child.pid").read_text().strip())
            with self.assertRaises(ProcessLookupError):
                os.kill(child_pid, 0)
        finally:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            if proc.poll() is None:
                proc.wait(timeout=5)
            if proc.stdout:
                proc.stdout.close()
            if proc.stderr:
                proc.stderr.close()

    def blocks_an_explicit_openspec_override_that_does_not_resolve(self):
        self.write_fake_docker(allow_image_inspect=True)
        (self.tree / "scripts").mkdir()
        shutil.copy(ROOT / "scripts/openspec", self.tree / "scripts/openspec")
        self.env["FACTORY_OPENSPEC_BIN"] = str(self.bin / "missing-openspec")
        result = self.readiness()
        self.assertIn("command-openspec", self.blockers(result))
        self.env["FACTORY_OPENSPEC_BIN"] = str(self.bin / "openspec")
        self.assert_ready(self.readiness())

    def uses_the_trusted_openspec_launcher_and_explicit_override_for_intake(self):
        change = self.tree / "openspec/changes/override-only"
        (change / "specs/example").mkdir(parents=True)
        for path, body in (
                (change / "proposal.md", "# Proposal\n\n## Cross-Spec Impact\nAdds an isolated example.\n\n## Surface Parity\ninternal-only: Intake fixture only.\n"),
                (change / "design.md", "# Design\n"),
                (change / "tasks.md", "- [x] Done\n"),
                (change / "specs/example/spec.md", "## ADDED Requirements\n\n### Requirement: Example admission\nThe example SHALL validate.\n\n#### Scenario: Example\n- WHEN validated\n- THEN it passes\n")):
            path.write_text(body)
        (self.tree / "openspec/specs").mkdir()
        candidate_launcher = self.tree / "scripts/openspec"
        candidate_launcher.parent.mkdir(parents=True)
        marker = self.tree / "candidate-openspec-ran"
        candidate_launcher.write_text(f"#!/bin/sh\ntouch '{marker}'\nexit 99\n")
        candidate_launcher.chmod(0o755)
        imported = self.tree / "candidate-module-imported"
        (self.tree / "pathlib.py").write_text(
            f"open({str(imported)!r}, 'w').write('imported')\nraise RuntimeError('candidate import')\n")
        override = self.bin / "openspec-override"
        calls = self.bin / "openspec-calls"
        override.write_text(f"#!/bin/sh\nprintf '%s|%s\\n' \"$PWD\" \"$*\" >>'{calls}'\n")
        override.chmod(0o755)
        (self.bin / "openspec").unlink()
        self.env["PATH"] = f"{self.bin}:/usr/bin:/bin"
        self.env["FACTORY_OPENSPEC_BIN"] = str(override)
        result = subprocess.run(
            [str(ROOT / "scripts/factory-intake"), "--tree", str(self.tree), "override-only"],
            env=self.env, capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("factory-intake: APPROVED (override-only)", result.stdout)
        self.assertEqual(len(calls.read_text().splitlines()), 2)
        self.assertTrue(all(line.startswith(f"{self.tree}|") for line in calls.read_text().splitlines()))
        self.assertFalse(marker.exists())
        self.assertFalse(imported.exists())

    def uses_a_relative_openspec_override_from_a_separate_caller(self):
        caller = self.tree / "caller"
        caller.mkdir()
        override = caller / "validator"
        override.write_text("#!/bin/sh\nprintf '%s\\n' \"$PWD\"\n")
        override.chmod(0o755)
        backend = self.tree / "backend"
        result = subprocess.run(
            [str(ROOT / "scripts/openspec"), "--backend-file", str(backend),
             "--tree", str(self.tree), "--version"],
            cwd=caller, env={**self.env, "FACTORY_OPENSPEC_BIN": "./validator"},
            capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), str(self.tree))
        self.assertEqual(backend.read_text().strip(), "local")

    def rejects_preflight_with_a_different_valid_target_image(self):
        for path in (self.tree / ".kit-image-digest",
                     self.tree / ".devcontainer/compose.yaml",
                     self.tree / "factory/runners/rust-devcontainer.yaml"):
            path.write_text(re.sub(r"sha256:[0-9a-f]{64}", "sha256:" + "a" * 64, path.read_text()))
        calls = self.bin / "docker-diff-image-calls"
        self.write_fake_docker(calls_path=calls)
        self.env.pop("FACTORY_PREFLIGHT_CMD")
        result = self.readiness("--offline")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["manifest"]["state"], "passed")
        self.assertEqual(checks["preflight"]["state"], "blocked")
        self.assertIn("image", checks["preflight"]["evidence"])
        self.assertEqual(checks["worker-inference-isolation"]["state"], "not-run")
        logged = calls.read_text() if calls.exists() else ""
        self.assertNotIn("target=/pki", logged)
        self.assertNotIn("network\ncreate", logged)
        self.assertNotIn("crust-factory-broker-", logged)

    def uses_the_pinned_openspec_image_for_readiness_fallback(self):
        self.env.pop("FACTORY_OPENSPEC_BIN")
        (self.bin / "openspec").unlink()
        calls = self.bin / "docker-calls"
        self.write_fake_docker(calls_path=calls, allow_image_inspect=True)
        self.env["OPENSPEC_IMAGE"] = "factory-openspec:explicit-test-pin"
        self.env["PATH"] = f"{self.bin}:/usr/bin:/bin"
        result = self.readiness("--offline")
        self.assert_ready(result)
        self.assertIn("image\ninspect\nfactory-openspec:explicit-test-pin", calls.read_text())

    def reports_offline_integrity_without_touching_remote_services(self):
        result = self.readiness("--offline")
        checks = self.assert_ready(result)
        report = json.loads(result.stdout)
        self.assertEqual(report["mode"], "offline")
        self.assertEqual(checks["manifest"]["state"], "passed")
        self.assertEqual(checks["preflight"]["state"], "passed")
        self.assertEqual(checks["worker-inference-isolation"]["state"], "passed")
        self.assertEqual(checks["key-validity"]["state"], "not-run")
        self.assertFalse((self.tree / ".reports").exists())

    def blocks_missing_commands_incomplete_preflight_and_broken_pins(self):
        self.env["FACTORY_GH_BIN"] = str(self.bin / "missing-gh")
        result = self.readiness()
        self.assertEqual(result.returncode, 1)
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["command-gh"]["state"], "blocked")
        del self.env["FACTORY_GH_BIN"]
        preflight = self.bin / "preflight"
        for body in ("#!/bin/sh\nexit 1\n", "#!/bin/sh\nprintf 'not ready\\n'\n"):
            preflight.write_text(body)
            result = self.readiness()
            self.assertEqual(result.returncode, 1)
            checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
            self.assertEqual(checks["preflight"]["state"], "blocked")
        preflight.write_text("#!/bin/sh\nprintf 'preflight: ready\\n'\n")
        self.env["FACTORY_PREFLIGHT_CMD"] = str(self.bin / "missing-preflight")
        result = self.readiness()
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(result.returncode, 1)
        self.assertEqual(checks["preflight"]["state"], "not-run")
        self.env["FACTORY_PREFLIGHT_CMD"] = str(preflight)
        runner = self.tree / "factory/runners/rust-devcontainer.yaml"
        runner.write_text(re.sub(r"sha256:[0-9a-f]{64}", "sha256:" + "a" * 64, runner.read_text()))
        result = self.readiness(human=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn("blocked manifest", result.stdout)
        self.assertIn("factory-contract", result.stdout)

    def reports_key_smoke_only_when_requested_without_exposing_the_key(self):
        calls = self.bin / "docker-calls"
        self.write_fake_docker(
            calls_path=calls,
            smoke_output='{"type":"result","is_error":false,"result":"FACTORY_KEY_OK"}',
        )
        self.env["FACTORY_API_KEY"] = "fk-secret-test-value"
        result = self.readiness()
        checks = self.assert_ready(result)
        self.assertNotIn("crust-factory-key-smoke-", calls.read_text())
        self.assertNotIn("fk-secret-test-value", calls.read_text())
        self.assertIn("--network\nnone", calls.read_text())
        calls.unlink()
        self.assertEqual(checks["key-validity"]["state"], "not-run")
        self.assertEqual(checks["droid-in-image"]["state"], "passed")
        result = self.readiness("--key-smoke")
        checks = self.assert_ready(result)
        self.assertEqual(checks["key-validity"]["state"], "passed")
        self.assertEqual(checks["end-to-end-delivery"]["state"], "not-run")
        invocations = calls.read_text().split("--\n")
        argv = next(call for call in invocations if "crust-factory-key-smoke-" in call).splitlines()
        name = argv[argv.index("--name") + 1]
        self.assertIn(f"rm\n--force\n{name}\n", invocations[-2] + "\n")
        self.assertNotIn("fk-secret-test-value", calls.read_text() + result.stdout + result.stderr)
        self.assertIn("FACTORY_API_KEY", argv)
        self.assertIn("--read-only", argv)
        self.assertNotIn("docker.sock", " ".join(argv))
        mounts = [argv[i + 1] for i, arg in enumerate(argv) if arg in ("--mount", "-v", "--volume")]
        self.assertEqual(len(mounts), 1)
        self.assertTrue(mounts[0].endswith(",target=/opt/droid,readonly"))
        self.write_fake_docker(
            smoke_output='{"type":"result","is_error":true,"result":"Authentication failed"}',
            smoke_fail=True,
        )
        result = self.readiness("--key-smoke")
        checks = {c["id"]: c for c in json.loads(result.stdout)["checks"]}
        self.assertEqual(result.returncode, 1)
        self.assertEqual(checks["key-validity"]["state"], "blocked")
        del self.env["FACTORY_API_KEY"]
        result = self.readiness("--key-smoke")
        self.assertEqual(result.returncode, 1)

    def reports_online_capabilities_without_enabling_queued_auto_merge(self):
        shutil.copytree(ROOT / ".github", self.tree / ".github")
        head = "a" * 40
        base_sha = "c" * 40
        state = json.dumps({"head": head, "securityReviewedHead": head,
                            "securityReviewedBase": base_sha, "findings": []})
        body = (f"<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-state:v1 {state} -->\n"
                f"Security review: no findings.\n"
                f"<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->")
        responses = {
            "user": {"login": "maintainer"},
            "repos/LesserLasagna/Crust": {"permissions": {"push": True},
                                         "allow_auto_merge": False, "allow_squash_merge": False},
            "project": {"id": "PVT_test"},
            "graphql": {"data": {"node": {"id": "PVT_test", "viewerCanUpdate": True}}},
            "repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1": [
                {"type": "pull_request", "ruleset_id": 123,
                 "parameters": {"required_review_thread_resolution": True,
                                "allowed_merge_methods": ["merge"]}},
                {"type": "required_status_checks", "ruleset_id": 123, "parameters": {
                    "strict_required_status_checks_policy": True,
                    "required_status_checks": [{"context": "gate"}]}}],
            "repos/LesserLasagna/Crust/collaborators/maintainer/permission": {
                "permission": "admin", "role_name": "admin"},
            "graphql:rulesets": {"data": {"repository": {
                "rulesets": {"pageInfo": {"hasNextPage": False}, "nodes": [
                    {"databaseId": 123, "enforcement": "ACTIVE", "bypassActors": {
                        "pageInfo": {"hasNextPage": False}, "nodes": [
                            {"bypassMode": "ALWAYS", "organizationAdmin": False,
                             "repositoryRoleName": "Admin", "actor": None}]}}]},
                "ref": {"name": "main", "branchProtectionRule": None}}}},
            "repos/LesserLasagna/Crust/actions/workflows": {"workflows": [
                {"path": f".github/workflows/{name}.yml", "state": "active"}
                for name in ("gate", "droid-review", "feature-pipeline")]},
            "pulls": [{"number": 40, "headRefOid": head, "baseRefName": "main",
                      "baseRefOid": base_sha}],
            "repos/LesserLasagna/Crust/issues/40/comments?per_page=100": [
                {"user": {"login": "github-actions[bot]"}, "body": body}],
            "repos/LesserLasagna/Crust/actions/runs/7": {
                "status": "completed", "conclusion": "success", "event": "pull_request",
                "head_sha": head, "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                "pull_requests": [{"number":40, "base":{"ref":"main","sha":base_sha}}]},
            "repos/LesserLasagna/Crust/actions/runs/7/attempts/1/jobs?per_page=100": {
                "jobs": [{"status":"completed", "conclusion":"success", "steps":[
                    {"name":name, "status":"completed", "conclusion":"success"} for name in (
                        "Run Droid Auto Review", "Verify the pinned review environment")]}]},
            f"repos/LesserLasagna/Crust/actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100": {
                "total_count": 1, "workflow_runs": [{
                    "id": 7, "status": "completed", "conclusion": "success", "event": "pull_request",
                    "head_sha": head, "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                    "pull_requests": [{"number": 40, "base": {"ref": "main", "sha": base_sha}}],
                }]},
            "repos/LesserLasagna/Crust/actions/secrets": {
                "secrets": [{"name": "FACTORY_API_KEY"}]},
        }
        for name, ref in (("gate", "main"), ("droid-review", "main"), ("droid-review", head)):
            responses[f"repos/LesserLasagna/Crust/contents/.github/workflows/{name}.yml?ref={ref}"] = {
                "encoding": "base64", "content": base64.b64encode(
                    (self.tree / f".github/workflows/{name}.yml").read_bytes()).decode()}
        response_path = self.bin / "responses.json"
        response_path.write_text(json.dumps(responses))
        script = self.bin / "forge.py"
        expected_query = ATOMIC_DESTINATION_QUERY
        self.assertEqual(expected_query.count("{"), expected_query.count("}"))
        for forbidden in ("... on RepositoryRole", "... on Integration", "... on App",
                          "repositoryRoleDatabaseId", "deployKey", "enterpriseOwner", "enterpriseRole"):
            self.assertNotIn(forbidden, expected_query)
        self.assertIn("lockBranch", expected_query)
        self.assertIn("pushAllowances", expected_query)
        script.write_text(
            "import json, pathlib, sys\n"
            "root=pathlib.Path(__file__).parent\n"
            "args=sys.argv[1:]\n"
            "with (root/'calls').open('a') as out: out.write(json.dumps(args)+'\\n')\n"
            "data=json.loads((root/'responses.json').read_text())\n"
            "key=args[1] if args[0]=='api' else 'project' if args[:2]==['project','view'] else 'pulls'\n"
            "if key=='graphql':\n"
            "    query=next((a for a in args if a.startswith('query=')),'')[6:]\n"
            f"    if query == {expected_query!r}: key='graphql:rulesets'\n"
            "    elif 'ProjectV2' in query: key='graphql'\n"
            "    else: sys.exit(1)\n"
            "if key not in data: sys.exit(1)\n"
            "entry=data[key]\n"
            "headers='HTTP/2.0 200 OK\\nX-OAuth-Scopes: repo, workflow, project\\n'\n"
            "if isinstance(entry, dict) and '_body' in entry:\n"
            "    if entry.get('_link'): headers += 'Link: ' + entry['_link'] + '\\n'\n"
            "    entry = entry['_body']\n"
            "if '--include' in args: print(headers)\n"
            "print(json.dumps(entry))\n")
        (self.bin / "gh").write_text(f'#!/bin/sh\nexec python3 "{script}" "$@"\n')
        result = self.readiness("--online")
        checks = self.assert_ready(result)
        self.assertEqual(checks["atomic-merge-destination"]["state"], "passed")
        self.assertEqual(checks["branch-protection"]["state"], "passed")
        self.assertEqual(checks["review-evidence"]["state"], "passed")
        self.assertEqual(checks["key-presence"]["state"], "passed")
        self.assertEqual(checks["key-validity"]["state"], "not-run")
        all_calls = list(map(json.loads, (self.bin / "calls").read_text().splitlines()))
        for args in all_calls:
            self.assertNotIn(args[1], ("edit", "item-add", "create", "merge", "close"))
            self.assertNotIn("mutation", " ".join(args))
        rules_calls = [args for args in all_calls if args[0] == "api" and "rules/branches/main" in args[1]]
        self.assertEqual(len(rules_calls), 1)
        responses["graphql"]["data"]["node"]["viewerCanUpdate"] = False
        responses["repos/LesserLasagna/Crust/actions/runs/7"]["conclusion"] = "skipped"
        response_path.write_text(json.dumps(responses))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(result.returncode, 1)
        self.assertEqual(checks["project-access"]["state"], "blocked")
        self.assertEqual(checks["review-evidence"]["state"], "blocked")
        baseline = json.loads(json.dumps(responses))
        baseline["graphql"]["data"]["node"]["viewerCanUpdate"] = True
        baseline["repos/LesserLasagna/Crust/actions/runs/7"]["conclusion"] = "success"
        cases = [
            ("user", {"login": "github-actions[bot]"}, "identity"),
            ("repos/LesserLasagna/Crust", {"permissions": {"push": False}}, "repository-pr-events"),
            ("repos/LesserLasagna/Crust/actions/workflows", {"workflows": []}, "workflow-triggers"),
            ("repos/LesserLasagna/Crust/contents/.github/workflows/droid-review.yml?ref=main",
             {"encoding": "base64", "content": base64.b64encode(
                 (self.tree / ".github/workflows/droid-review.yml").read_text().replace(
                     "opened, edited,", "opened,").encode()).decode()}, "workflow-triggers"),
            ("repos/LesserLasagna/Crust/actions/runs/7", {"status": "in_progress"}, "review-evidence"),
            ("repos/LesserLasagna/Crust/actions/runs/7/attempts/1/jobs?per_page=100",
             {"jobs":[{"status":"completed","conclusion":"success","steps":[]}]}, "review-evidence"),
            ("repos/LesserLasagna/Crust/actions/runs/7",
             {**baseline["repos/LesserLasagna/Crust/actions/runs/7"], "head_sha": "b" * 40}, "review-evidence"),
            ("repos/LesserLasagna/Crust/actions/runs/7",
             {**baseline["repos/LesserLasagna/Crust/actions/runs/7"],
              "pull_requests": [{"number":40, "base":{"ref":"release","sha":base_sha}}]},
             "review-evidence"),
            ("repos/LesserLasagna/Crust/issues/40/comments?per_page=100",
             [{"user": {"login": "untrusted"}, "body": body}], "review-evidence"),
            ("repos/LesserLasagna/Crust/issues/40/comments?per_page=100",
             [{"user": {"login": "github-actions[bot]"},
               "body": body.replace("Security review: no findings.", "")}], "review-evidence"),
            ("repos/LesserLasagna/Crust/issues/40/comments?per_page=100",
             [{"user": {"login": "github-actions[bot]"},
               "body": body.replace(f'"securityReviewedBase": "{base_sha}"', '"securityReviewedBase": "' + "0" * 40 + '"')}],
             "review-evidence"),
            ("repos/LesserLasagna/Crust/issues/40/comments?per_page=100",
             [{"user": {"login": "github-actions[bot]"},
               "body": body.replace(f', "securityReviewedBase": "{base_sha}"', "")}],
             "review-evidence"),
            ("repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1", [], "branch-protection"),
            ("repos/LesserLasagna/Crust/collaborators/maintainer/permission",
             {"permission": "read", "role_name": "read"}, "atomic-merge-destination"),
            ("graphql:rulesets", {"data": {"repository": {
                "rulesets": {"pageInfo": {"hasNextPage": False}, "nodes": []},
                "ref": {"name": "main", "branchProtectionRule": None}}}},
             "atomic-merge-destination"),
            ("repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1", [
                {"type": "pull_request",
                 "parameters": {"required_review_thread_resolution": True,
                                "allowed_merge_methods": ["squash"]}},
                {"type": "required_status_checks", "ruleset_id": 123, "parameters": {
                    "strict_required_status_checks_policy": True,
                    "required_status_checks": [{"context": "gate"}]}}], "atomic-merge-destination"),
            # Finding 4: separate required_linear_history ruleset without matching bypass must block.
            ("repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1", [
                {"type": "pull_request", "ruleset_id": 123,
                 "parameters": {"required_review_thread_resolution": True,
                                "allowed_merge_methods": ["squash"]}},
                {"type": "required_status_checks", "ruleset_id": 123, "parameters": {
                    "strict_required_status_checks_policy": True,
                    "required_status_checks": [{"context": "gate"}]}},
                {"type": "required_linear_history", "ruleset_id": 456}], "atomic-merge-destination"),
            # Finding 5: classic branchProtectionRule enforcing protection on main must block.
            ("graphql:rulesets", {"data": {"repository": {
                "rulesets": baseline["graphql:rulesets"]["data"]["repository"]["rulesets"],
                "ref": {"name": "main", "branchProtectionRule": {
                    "pattern": "main", "isAdminEnforced": True, "requiresLinearHistory": False,
                    "requiresApprovingReviews": True, "requiredApprovingReviewCount": 1,
                    "requiresCodeOwnerReviews": False, "requireLastPushApproval": False,
                    "restrictsPushes": False, "requiresStatusChecks": False,
                    "requiresCommitSignatures": False, "requiresConversationResolution": False,
                    "requiresDeployments": False}}}}},
             "atomic-merge-destination"),
        ]
        for endpoint, value, rejected in cases:
            with self.subTest(check=rejected, endpoint=endpoint):
                response_path.write_text(json.dumps({**baseline, endpoint: value}))
                result = self.readiness("--online")
                checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
                self.assertEqual(result.returncode, 1)
                self.assertEqual(checks[rejected]["state"], "blocked")
        # Snapshot disagreement: REST active rules reference ruleset 123, while GraphQL reports EVALUATE.
        evaluate = json.loads(json.dumps(baseline))
        evaluate["graphql:rulesets"]["data"]["repository"]["rulesets"]["nodes"][0][
            "enforcement"] = "EVALUATE"
        response_path.write_text(json.dumps(evaluate))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Finding 6: page-2 unbypassable PR ruleset after 30 page-1 rules must block readiness.
        paginated = json.loads(json.dumps(baseline))
        page1 = baseline["repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1"] + [
            {"type": "deletion", "ruleset_id": 123} for _ in range(28)]
        paginated["repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1"] = {
            "_link": '<https://api.github.com/repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=2>; rel="next"',
            "_body": page1}
        paginated["repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=2"] = [
            {"type": "pull_request", "ruleset_id": 999,
             "parameters": {"required_review_thread_resolution": True,
                            "allowed_merge_methods": ["squash"]}}]
        paginated["graphql:rulesets"]["data"]["repository"]["rulesets"]["nodes"].append(
            {"databaseId": 999, "enforcement": "ACTIVE",
             "bypassActors": {"pageInfo": {"hasNextPage": False}, "nodes": []}})
        response_path.write_text(json.dumps(paginated))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Team bypass recognized on page 2 of user/teams with strict org matching.
        team_case = json.loads(json.dumps(baseline))
        team_case["graphql:rulesets"]["data"]["repository"]["rulesets"]["nodes"][0][
            "bypassActors"]["nodes"] = [{
                "bypassMode": "ALWAYS", "organizationAdmin": False,
                "repositoryRoleName": None,
                "actor": {"__typename": "Team", "slug": "release-bots",
                          "organization": {"login": "LesserLasagna"}}}]
        team_case["user/teams?per_page=100&page=1"] = {
            "_link": '<https://api.github.com/user/teams?per_page=100&page=2>; rel="next"',
            "_body": [{"slug": "release-bots", "organization": {"login": "OtherOrg"}}]}
        team_case["user/teams?per_page=100&page=2"] = [
            {"slug": "release-bots", "organization": {"login": "LesserLasagna"}}]
        response_path.write_text(json.dumps(team_case))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "passed")
        # Same team slug in an unrelated org only must remain blocked.
        team_case["user/teams?per_page=100&page=2"] = []
        response_path.write_text(json.dumps(team_case))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Schema-shaped organizationAdmin bypass hits orgs/<owner>/memberships/<login>.
        org_admin = json.loads(json.dumps(baseline))
        org_admin["graphql:rulesets"]["data"]["repository"]["rulesets"]["nodes"][0][
            "bypassActors"]["nodes"] = [{
                "bypassMode": "ALWAYS", "organizationAdmin": True,
                "repositoryRoleName": None, "actor": None}]
        org_admin["orgs/LesserLasagna/memberships/maintainer"] = {"role": "admin", "state": "active"}
        response_path.write_text(json.dumps(org_admin))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "passed")
        # App-only bypass actor cannot match the user-token credential contract.
        app_only = json.loads(json.dumps(baseline))
        app_only["graphql:rulesets"]["data"]["repository"]["rulesets"]["nodes"][0][
            "bypassActors"]["nodes"] = [{
                "bypassMode": "ALWAYS", "organizationAdmin": False,
                "repositoryRoleName": None, "actor": {"__typename": "App"}}]
        response_path.write_text(json.dumps(app_only))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Classic lock-only rule blocks direct pushes even when admin bypass is otherwise available.
        locked = json.loads(json.dumps(baseline))
        locked["graphql:rulesets"]["data"]["repository"]["ref"]["branchProtectionRule"] = {
            "pattern": "main", "isAdminEnforced": False, "lockBranch": True,
            "requiresLinearHistory": False, "requiresApprovingReviews": False,
            "requiredApprovingReviewCount": 0, "requiresCodeOwnerReviews": False,
            "requireLastPushApproval": False, "restrictsPushes": False,
            "requiresStatusChecks": False, "requiresCommitSignatures": False,
            "requiresConversationResolution": False, "requiresDeployments": False,
            "pushAllowances": {"pageInfo": {"hasNextPage": False}, "nodes": []}}
        response_path.write_text(json.dumps(locked))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Active required_signatures ruleset and classic requiresCommitSignatures both block unsigned merges.
        sig_ruleset = json.loads(json.dumps(baseline))
        sig_ruleset["repos/LesserLasagna/Crust/rules/branches/main?per_page=100&page=1"].append(
            {"type": "required_signatures", "ruleset_id": 123})
        response_path.write_text(json.dumps(sig_ruleset))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        sig_classic = json.loads(json.dumps(locked))
        sig_classic["graphql:rulesets"]["data"]["repository"]["ref"]["branchProtectionRule"].update(
            lockBranch=False, requiresCommitSignatures=True)
        response_path.write_text(json.dumps(sig_classic))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Classic push-restriction-only rule allows an explicitly allowlisted non-admin writer.
        allowlisted = json.loads(json.dumps(baseline))
        allowlisted["repos/LesserLasagna/Crust/collaborators/maintainer/permission"] = {
            "permission": "write", "role_name": "write"}
        allowlisted["graphql:rulesets"]["data"]["repository"]["rulesets"]["nodes"][0][
            "bypassActors"]["nodes"] = [{
                "bypassMode": "ALWAYS", "organizationAdmin": False,
                "repositoryRoleName": None, "actor": {"__typename": "User", "login": "maintainer"}}]
        allowlisted["graphql:rulesets"]["data"]["repository"]["ref"]["branchProtectionRule"] = {
            "pattern": "main", "isAdminEnforced": True, "lockBranch": False,
            "requiresLinearHistory": False, "requiresApprovingReviews": False,
            "requiredApprovingReviewCount": 0, "requiresCodeOwnerReviews": False,
            "requireLastPushApproval": False, "restrictsPushes": True,
            "requiresStatusChecks": False, "requiresCommitSignatures": False,
            "requiresConversationResolution": False, "requiresDeployments": False,
            "pushAllowances": {"pageInfo": {"hasNextPage": False}, "nodes": [
                {"actor": {"__typename": "User", "login": "maintainer"}}]}}
        response_path.write_text(json.dumps(allowlisted))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "passed")
        # Push allowlist alone cannot satisfy other classic restrictions without admin bypass.
        allowlisted["graphql:rulesets"]["data"]["repository"]["ref"]["branchProtectionRule"][
            "requiresStatusChecks"] = True
        response_path.write_text(json.dumps(allowlisted))
        result = self.readiness("--online")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # Nullable GraphQL ruleset connections and nodes report blocked instead of crashing.
        for label, mutation in (
            ("null-rulesets", lambda d: d["data"]["repository"].__setitem__("rulesets", None)),
            ("null-ruleset-node", lambda d: d["data"]["repository"]["rulesets"].__setitem__("nodes", [None])),
            ("null-bypass-node", lambda d: d["data"]["repository"]["rulesets"]["nodes"][0][
                "bypassActors"].__setitem__("nodes", [None])),
            ("null-main-ref", lambda d: d["data"]["repository"].__setitem__("ref", None)),
        ):
            with self.subTest(nullable=label):
                nullable = json.loads(json.dumps(baseline))
                mutation(nullable["graphql:rulesets"])
                response_path.write_text(json.dumps(nullable))
                result = self.readiness("--online")
                checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
                self.assertEqual(result.returncode, 1)
                self.assertEqual(checks["atomic-merge-destination"]["state"], "blocked")
        # When no open reviewable same-repo PR targeting main exists (GitHub clears
        # run.pull_requests on closed/merged PRs), review-evidence is honestly reported
        # as not-run (required=False) rather than falsely passed or blocking startup.
        for label, pulls in (
            ("no-open-prs", []),
            ("only-dependabot-open", [{"number": 41, "state": "OPEN", "isDraft": False,
                                       "isCrossRepository": False, "author": {"login": "app/dependabot"},
                                       "headRefOid": head, "baseRefName": "main", "baseRefOid": base_sha}]),
            ("only-draft-open", [{"number": 41, "state": "OPEN", "isDraft": True,
                                  "isCrossRepository": False, "author": {"login": "maintainer"},
                                  "headRefOid": head, "baseRefName": "main", "baseRefOid": base_sha}]),
            ("only-fork-open", [{"number": 41, "state": "OPEN", "isDraft": False,
                                 "isCrossRepository": True, "author": {"login": "contrib"},
                                 "headRefOid": head, "baseRefName": "main", "baseRefOid": base_sha}]),
            ("only-non-main-open", [{"number": 40, "state": "OPEN", "isDraft": False,
                                     "isCrossRepository": False, "author": {"login": "maintainer"},
                                     "headRefOid": head, "baseRefName": "release", "baseRefOid": base_sha}]),
        ):
            with self.subTest(unavailable_review=label):
                case = json.loads(json.dumps(baseline))
                case["pulls"] = pulls
                case["repos/LesserLasagna/Crust/issues/41/comments?per_page=100"] = []
                response_path.write_text(json.dumps(case))
                result = self.readiness("--online")
                checks = self.assert_ready(result)
                self.assertEqual(checks["review-evidence"]["state"], "not-run")
                self.assertFalse(checks["review-evidence"]["required"])
        # Oversized (>1 MiB) comments on an excluded draft PR must still yield optional not-run,
        # while oversized comments on a reviewable PR or a full open-PR page remain blocked.
        oversized_comments = [{"user": {"login": "maintainer"}, "body": "x" * 60000} for _ in range(20)]
        draft_oversized = json.loads(json.dumps(baseline))
        draft_oversized["pulls"] = [{"number": 41, "state": "OPEN", "isDraft": True,
                                     "isCrossRepository": False, "author": {"login": "maintainer"},
                                     "headRefOid": head, "baseRefName": "main", "baseRefOid": base_sha}]
        draft_oversized["repos/LesserLasagna/Crust/issues/41/comments?per_page=100"] = oversized_comments
        response_path.write_text(json.dumps(draft_oversized))
        result = self.readiness("--online")
        checks = self.assert_ready(result)
        self.assertEqual(checks["review-evidence"]["state"], "not-run")
        self.assertFalse(checks["review-evidence"]["required"])
        # Open reviewable PRs with empty run.pull_requests, oversized comments, or truncated open PR pages remain blocked.
        for label, mutate in (
            ("open-pr-empty-run-prs", lambda d: d["repos/LesserLasagna/Crust/actions/runs/7"].__setitem__(
                "pull_requests", [])),
            ("reviewable-oversized-comments", lambda d: d.__setitem__(
                "repos/LesserLasagna/Crust/issues/40/comments?per_page=100", oversized_comments)),
            ("truncated-open-pr-page", lambda d: d.__setitem__(
                "pulls", [{"number": 41, "state": "OPEN", "isDraft": True,
                           "isCrossRepository": False, "author": {"login": "maintainer"},
                           "headRefOid": head, "baseRefName": "main", "baseRefOid": base_sha}
                          for _ in range(10)])),
        ):
            with self.subTest(blocked_review=label):
                case = json.loads(json.dumps(baseline))
                case["repos/LesserLasagna/Crust/issues/41/comments?per_page=100"] = []
                mutate(case)
                response_path.write_text(json.dumps(case))
                result = self.readiness("--online")
                checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
                self.assertEqual(result.returncode, 1)
                self.assertEqual(checks["review-evidence"]["state"], "blocked")
                self.assertTrue(checks["review-evidence"]["required"])
        # An open reviewable PR with a completed current-head review that reported open
        # findings still proves the automatic review pipeline executed; malformed finding
        # states remain blocked.
        open_finding_state = json.dumps({
            "head": head,
            "securityReviewedHead": head,
            "securityReviewedBase": base_sha,
            "findings": [{
                "id": "f-real-bug",
                "sev": "P2",
                "state": "open",
                "finding": {"id": "f-real-bug", "severity": "P2", "state": "open"},
            }],
        })
        quoted_skip_state = json.dumps({
            "head": head,
            "securityReviewedHead": head,
            "securityReviewedBase": base_sha,
            "findings": [{
                "id": "f-skip-quote",
                "sev": "P2",
                "state": "resolved",
                "finding": {
                    "id": "f-skip-quote",
                    "severity": "P2",
                    "state": "resolved",
                    "body": "Handles Review skipped banner in summary text.",
                },
            }],
        })
        for label, state_json, summary_line in (
            ("open-code-finding", open_finding_state, "Security review: no findings."),
            ("open-security-finding", open_finding_state, "Security review: 1 finding."),
            ("quoted-skip-phrase", quoted_skip_state,
             "### ✅ Looks good to merge\nVerified Review skipped handling in prose.\nSecurity review: no findings."),
        ):
            with self.subTest(open_finding_review=label):
                case = json.loads(json.dumps(baseline))
                case["repos/LesserLasagna/Crust/issues/40/comments?per_page=100"] = [{
                    "user": {"login": "github-actions[bot]"},
                    "body": (
                        "<!-- droid-review-summary:v1 -->\n"
                        f"<!-- droid-review-state:v1 {state_json} -->\n"
                        f"{summary_line}\n"
                        f"<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->"
                    ),
                }]
                response_path.write_text(json.dumps(case))
                result = self.readiness("--online")
                checks = self.assert_ready(result)
                self.assertEqual(checks["review-evidence"]["state"], "passed")
        bad_finding_state = json.dumps({
            "head": head,
            "securityReviewedHead": head,
            "securityReviewedBase": base_sha,
            "findings": [{"id": "f-bad", "sev": "P2", "state": "bogus"}],
        })
        for label, bad_body in (
            ("invalid-finding-state",
             f"<!-- droid-review-summary:v1 -->\n<!-- droid-review-state:v1 {bad_finding_state} -->\n"
             f"Security review: no findings.\n<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->"),
            ("skipped-security-line",
             f"<!-- droid-review-summary:v1 -->\n<!-- droid-review-state:v1 {open_finding_state} -->\n"
             f"Security review: skipped.\n<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->"),
            ("skipped-rerun-with-historical-security-summary",
             f"<!-- droid-review-summary:v1 -->\n<!-- droid-review-state:v1 {open_finding_state} -->\n"
             f"### ⏭️ Review skipped\n\n"
             f"<details><summary>Previous review</summary>\nSecurity review: 1 finding.\n</details>\n"
             f"<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->"),
            ("skipped-banner-with-top-level-security-summary",
             f"<!-- droid-review-summary:v1 -->\n<!-- droid-review-state:v1 {open_finding_state} -->\n"
             f"### Review skipped\nSecurity review: 1 finding.\n"
             f"<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->"),
        ):
            with self.subTest(malformed_open_review=label):
                case = json.loads(json.dumps(baseline))
                case["repos/LesserLasagna/Crust/issues/40/comments?per_page=100"] = [{
                    "user": {"login": "github-actions[bot]"},
                    "body": bad_body,
                }]
                response_path.write_text(json.dumps(case))
                result = self.readiness("--online")
                checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
                self.assertEqual(result.returncode, 1)
                self.assertEqual(checks["review-evidence"]["state"], "blocked")
        # When main updated .github/workflows/droid-review.yml after an open PR branched
        # off its base commit (so head matches base_sha, base_sha is an ancestor of main,
        # and the PR's base-commit review otherwise passes completed_review), online
        # readiness reports review-evidence as not-run (required=False) so pipeline
        # startup is not deadlocked before refreshing the PR onto main.
        stale_review_wf = (self.tree / ".github/workflows/droid-review.yml").read_bytes() + b"\n# older base\n"
        stale_b64 = base64.b64encode(stale_review_wf).decode()
        stale_case = json.loads(json.dumps(baseline))
        stale_case[f"repos/LesserLasagna/Crust/contents/.github/workflows/droid-review.yml?ref={head}"] = {
            "encoding": "base64", "content": stale_b64,
        }
        stale_case[f"repos/LesserLasagna/Crust/contents/.github/workflows/droid-review.yml?ref={base_sha}"] = {
            "encoding": "base64", "content": stale_b64,
        }
        stale_case[f"repos/LesserLasagna/Crust/compare/{base_sha}...main"] = {"status": "ahead"}
        stale_case["repos/LesserLasagna/Crust/issues/40/comments?per_page=100"] = [{
            "user": {"login": "github-actions[bot]"},
            "body": (
                f"<!-- droid-review-summary:v1 -->\n<!-- droid-review-state:v1 {open_finding_state} -->\n"
                f"Security review: 1 open finding.\n"
                f"<!-- droid-review-completed:v1 head={head} run=7 attempt=1 -->"
            ),
        }]
        # Also include an earlier unrelated failing PR to match production (e.g. failed PR + stale PR).
        failing_head = "e" * 40
        stale_case["pulls"] = [
            {"number": 42, "state": "OPEN", "isDraft": False, "isCrossRepository": False,
             "author": {"login": "maintainer"}, "headRefOid": failing_head,
             "baseRefName": "main", "baseRefOid": base_sha},
            {"number": 40, "state": "OPEN", "isDraft": False, "isCrossRepository": False,
             "author": {"login": "maintainer"}, "headRefOid": head,
             "baseRefName": "main", "baseRefOid": base_sha},
        ]
        stale_case["repos/LesserLasagna/Crust/issues/42/comments?per_page=100"] = []
        stale_case[
            f"repos/LesserLasagna/Crust/actions/workflows/droid-review.yml/runs?head_sha={failing_head}&event=pull_request&per_page=100"
        ] = {"total_count": 0, "workflow_runs": []}
        stale_case[f"repos/LesserLasagna/Crust/contents/.github/workflows/droid-review.yml?ref={failing_head}"] = {
            "encoding": "base64",
            "content": base64.b64encode((self.tree / ".github/workflows/droid-review.yml").read_bytes()).decode(),
        }
        response_path.write_text(json.dumps(stale_case))
        result = self.readiness("--online")
        checks = self.assert_ready(result)
        self.assertEqual(checks["review-evidence"]["state"], "not-run")
        self.assertFalse(checks["review-evidence"]["required"])
        # If another open PR passes against current main, review-evidence still upgrades to passed.
        current_head = "f" * 40
        current_state = json.dumps({"head": current_head, "securityReviewedHead": current_head,
                                    "securityReviewedBase": base_sha, "findings": []})
        upgrade_case = json.loads(json.dumps(stale_case))
        upgrade_case["pulls"].append(
            {"number": 43, "state": "OPEN", "isDraft": False, "isCrossRepository": False,
             "author": {"login": "maintainer"}, "headRefOid": current_head,
             "baseRefName": "main", "baseRefOid": base_sha},
        )
        upgrade_case["repos/LesserLasagna/Crust/issues/43/comments?per_page=100"] = [{
            "user": {"login": "github-actions[bot]"},
            "body": (
                f"<!-- droid-review-summary:v1 -->\n<!-- droid-review-state:v1 {current_state} -->\n"
                f"Security review: no findings.\n"
                f"<!-- droid-review-completed:v1 head={current_head} run=8 attempt=1 -->"
            ),
        }]
        upgrade_case[f"repos/LesserLasagna/Crust/contents/.github/workflows/droid-review.yml?ref={current_head}"] = {
            "encoding": "base64",
            "content": base64.b64encode((self.tree / ".github/workflows/droid-review.yml").read_bytes()).decode(),
        }
        upgrade_case["repos/LesserLasagna/Crust/actions/runs/8"] = {
            "status": "completed", "conclusion": "success", "event": "pull_request",
            "head_sha": current_head, "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
            "pull_requests": [{"number": 43, "base": {"ref": "main", "sha": base_sha}}],
        }
        upgrade_case["repos/LesserLasagna/Crust/actions/runs/8/attempts/1/jobs?per_page=100"] = (
            baseline["repos/LesserLasagna/Crust/actions/runs/7/attempts/1/jobs?per_page=100"]
        )
        upgrade_case[
            f"repos/LesserLasagna/Crust/actions/workflows/droid-review.yml/runs?head_sha={current_head}&event=pull_request&per_page=100"
        ] = {"total_count": 0, "workflow_runs": []}
        response_path.write_text(json.dumps(upgrade_case))
        result = self.readiness("--online")
        checks = self.assert_ready(result)
        self.assertEqual(checks["review-evidence"]["state"], "passed")
        # Stale-workflow fallback must remain strictly fail-closed when the PR itself
        # modified droid-review.yml, base_sha is not strictly behind main, the review
        # itself is invalid, or the open PR page is truncated.
        for label, mutate in (
            ("pr-edited-workflow", lambda d: d.__setitem__(
                f"repos/LesserLasagna/Crust/contents/.github/workflows/droid-review.yml?ref={head}",
                {"encoding": "base64", "content": base64.b64encode(stale_review_wf + b"# pr edit\n").decode()})),
            ("base-diverged-from-main", lambda d: d.__setitem__(
                f"repos/LesserLasagna/Crust/compare/{base_sha}...main", {"status": "diverged"})),
            ("base-identical-to-main", lambda d: d.__setitem__(
                f"repos/LesserLasagna/Crust/compare/{base_sha}...main", {"status": "identical"})),
            ("stale-review-skipped", lambda d: d["repos/LesserLasagna/Crust/actions/runs/7"].__setitem__(
                "conclusion", "skipped")),
            ("stale-truncated-open-pr-page", lambda d: d.__setitem__(
                "pulls", d["pulls"] + [
                    {"number": 50 + idx, "state": "OPEN", "isDraft": True, "isCrossRepository": False,
                     "author": {"login": "maintainer"}, "headRefOid": head,
                     "baseRefName": "main", "baseRefOid": base_sha}
                    for idx in range(8)
                ])),
        ):
            with self.subTest(stale_workflow_blocked=label):
                case = json.loads(json.dumps(stale_case))
                mutate(case)
                response_path.write_text(json.dumps(case))
                result = self.readiness("--online")
                checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
                self.assertEqual(result.returncode, 1)
                self.assertEqual(checks["review-evidence"]["state"], "blocked")
                self.assertTrue(checks["review-evidence"]["required"])


    def blocks_candidate_preflight_launcher_and_scrubs_credentials_after_manifest_failure(self):
        scripts = self.tree / "scripts"
        scripts.mkdir()
        marker = Path(self.temp.name) / "candidate-preflight-ran"
        (scripts / "in-container").write_text(
            f"#!/bin/sh\nprintf '%s' \"${{FACTORY_API_KEY:-missing}}\" >'{marker}'\n"
            "printf 'preflight: ready\\n'\n")
        (scripts / "in-container").chmod(0o755)
        (self.tree / ".kit-image-digest").unlink()
        calls = Path(self.temp.name) / "docker-probes.jsonl"
        docker = self.bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, sys\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    stream.write(json.dumps({'argv':sys.argv[1:], 'credentials':sorted("
            "set(os.environ) & {'GH_TOKEN','GITHUB_TOKEN','PIPELINE_GH_TOKEN','FACTORY_API_KEY'})})+'\\n')\n"
            "args=sys.argv[1:]\n"
            "if args[:3] == ['--context', 'default', 'compose'] and '--env-file' in args and 'config' in args: print('fixture-image')\n"
            "elif args[:3] == ['--context', 'default', 'compose'] and '--env-file' in args and 'run' in args: print('preflight: ready')\n"
            "sys.exit(0)\n")
        docker.chmod(0o755)
        self.env.pop("FACTORY_PREFLIGHT_CMD")
        self.env.update(FACTORY_API_KEY="fk-dummy-readiness",
                        GH_TOKEN="gh-dummy-readiness",
                        GITHUB_TOKEN="github-dummy-readiness",
                        PIPELINE_GH_TOKEN="pipeline-dummy-readiness",
                        RDC_REPORTS=str(Path(self.temp.name) / "reports"))
        result = self.readiness("--offline")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["manifest"]["state"], "blocked")
        self.assertEqual(checks["preflight"]["state"], "blocked")
        self.assertFalse(marker.exists())
        self.assertFalse(calls.exists())
        self.assertNotIn("fk-dummy-readiness", result.stdout + result.stderr)



    def blocks_devcontainer_preflight_bypass(self):
        self.env["RUST_DEVCONTAINER"] = "1"
        result = self.readiness("--offline")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["preflight"]["state"], "blocked")

    def uses_disposable_preflight_caches_and_reports(self):
        calls = self.tree / "preflight-calls.jsonl"
        docker = self.bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\nimport json, os, sys\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    stream.write(json.dumps({'argv':sys.argv[1:], 'env':dict(os.environ)})+'\\n')\n"
            "args=sys.argv[1:]\n"
            "if args[:3] == ['--context', 'default', 'compose'] and '--env-file' in args and 'config' in args: print('fixture-image')\n"
            "elif args[:3] == ['--context', 'default', 'compose'] and '--env-file' in args and 'run' in args: print('preflight: ready')\n")
        self.env.pop("FACTORY_PREFLIGHT_CMD")
        for _ in range(2):
            result = self.readiness("--offline")
            checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
            self.assertEqual(checks["preflight"]["state"], "passed", result.stdout)
        values = list(map(json.loads, calls.read_text().splitlines()))
        gates = [v for v in values if v["argv"][:3] == ["--context", "default", "compose"] and "preflight" in v["argv"]]
        self.assertEqual(len(gates), 2)
        owners = []
        for gate in gates:
            env = gate["env"]
            owner = env["RDC_OWNER"]
            owners.append(owner)
            self.assertEqual(env["RDC_CARGO_HOME_VOLUME"], "crust-factory-cargo-" + owner)
            self.assertEqual(env["RDC_GATE_TARGET_VOLUME"], "crust-factory-target-" + owner)
            self.assertEqual(env["COMPOSE_DISABLE_ENV_FILE"], "1")
            self.assertFalse(Path(env["RDC_REPORTS"]).exists())
            self.assertTrue(any(v["argv"] == ["--context", "default", "volume", "rm", "--force",
                                             "crust-factory-cargo-" + owner,
                                             "crust-factory-target-" + owner] for v in values))
        self.assertNotEqual(*owners)



    def uses_owned_cleanup_when_standalone_readiness_is_terminated(self):
        calls = Path(self.temp.name) / "terminated-calls.jsonl"
        pidfile = Path(self.temp.name) / "preflight.pid"
        docker = self.bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\nimport json, os, sys, time\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    stream.write(json.dumps({'argv':sys.argv[1:], 'env':dict(os.environ)})+'\\n')\n"
            "args=sys.argv[1:]\n"
            "if args[:3] == ['--context', 'default', 'compose'] and '--env-file' in args and 'config' in args: print('fixture-image')\n"
            "elif args[:3] == ['--context', 'default', 'compose'] and '--env-file' in args and 'run' in args and 'preflight' in args:\n"
            f"    open({str(pidfile)!r}, 'w').write(str(os.getpid()))\n"
            "    time.sleep(30)\n")
        self.env.pop("FACTORY_PREFLIGHT_CMD")
        self.env["RDC_IMAGE"] = "untrusted/local:override"
        process = subprocess.Popen(
            ["python3", "-B", str(ROOT / "scripts/factory-readiness"), "--tree", str(self.tree),
             "--json", "--offline"], env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, start_new_session=True)
        self.addCleanup(lambda: process.poll() is None and process.kill())
        deadline = time.monotonic() + 10
        while not pidfile.exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertTrue(pidfile.exists())
        preflight = int(pidfile.read_text())
        process.send_signal(signal.SIGTERM)
        process.communicate(timeout=20)
        self.assertNotEqual(process.returncode, 0)
        deadline = time.monotonic() + 5
        while Path(f"/proc/{preflight}").exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertFalse(Path(f"/proc/{preflight}").exists())
        values = list(map(json.loads, calls.read_text().splitlines()))
        probe = next(v["argv"] for v in values if "/opt/droid" in v["argv"])
        owner = probe[probe.index("--label") + 1].removeprefix("crust.factory.run=")
        self.assertEqual(probe[probe.index("--name") + 1], "crust-factory-droid-probe-" + owner)
        self.assertIn(["ps", "--all", "--quiet", "--filter", "label=crust.factory.run=" + owner],
                      [v["argv"] for v in values])
        gate = next(v for v in values if v["argv"][:3] == ["--context", "default", "compose"] and "preflight" in v["argv"])
        self.assertNotIn("RDC_IMAGE", gate["env"])
        owner = gate["env"]["RDC_OWNER"]
        self.assertIn(["--context", "default", "volume", "rm", "--force", "crust-factory-cargo-" + owner,
                       "crust-factory-target-" + owner], [v["argv"] for v in values])
        self.assertFalse(Path(gate["env"]["RDC_REPORTS"]).exists())

    def uses_owned_cleanup_when_a_hanging_droid_probe_is_terminated(self):
        calls = Path(self.temp.name) / "probe-calls.jsonl"
        pidfile = Path(self.temp.name) / "probe.pid"
        removed = Path(self.temp.name) / "probe-removed"
        docker = self.bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\nimport json, os, sys, time\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    stream.write(json.dumps(sys.argv[1:])+'\\n')\n"
            "args=sys.argv[1:]\n"
            "if '/opt/droid' in args:\n"
            f"    open({str(pidfile)!r}, 'w').write(str(os.getpid()))\n"
            "    time.sleep(30)\n"
            f"elif args[:3] == ['ps', '--all', '--quiet'] and not os.path.exists({str(removed)!r}):\n"
            "    print('abcdef123456')\n"
            f"elif args[:2] == ['rm', '--force']: open({str(removed)!r}, 'w').close()\n")
        process = subprocess.Popen(
            ["python3", "-B", str(ROOT / "scripts/factory-readiness"), "--tree", str(self.tree),
             "--json", "--offline"], env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, start_new_session=True)
        self.addCleanup(lambda: process.poll() is None and process.kill())
        deadline = time.monotonic() + 10
        while not pidfile.exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertTrue(pidfile.exists())
        probe_pid = int(pidfile.read_text())
        process.send_signal(signal.SIGTERM)
        process.communicate(timeout=20)
        self.assertNotEqual(process.returncode, 0)
        deadline = time.monotonic() + 5
        while Path(f"/proc/{probe_pid}").exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertFalse(Path(f"/proc/{probe_pid}").exists())
        values = list(map(json.loads, calls.read_text().splitlines()))
        probe = next(argv for argv in values if "/opt/droid" in argv)
        owner = probe[probe.index("--label") + 1].removeprefix("crust.factory.run=")
        listing = ["ps", "--all", "--quiet", "--filter", "label=crust.factory.run=" + owner]
        self.assertEqual(values[values.index(probe) + 1:],
                         [listing, ["rm", "--force", "abcdef123456"], listing])

    def uses_private_reports_for_hook_gates(self):
        repo = Path(self.temp.name) / "hook-repo"
        (repo / "scripts").mkdir(parents=True)
        subprocess.run(["git", "init", "-q", str(repo)], check=True, timeout=30)
        gate = repo / "scripts/gate"
        gate.write_text("#!/bin/sh\nexit 0\n")
        gate.chmod(0o755)
        subprocess.run(["git", "-C", str(repo), "add", "scripts/gate"], check=True, timeout=30)
        calls = Path(self.temp.name) / "hook-calls.jsonl"
        docker = self.bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\nimport json, os, sys\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    stream.write(json.dumps({'argv':sys.argv[1:], 'reports':os.environ.get('RDC_REPORTS'),"
            "'tree':os.environ.get('RDC_TREE')})+'\\n')\n"
            "if 'config' in sys.argv: print('fixture-image')\n")
        env = {key: value for key, value in os.environ.items() if key != "RDC_REPORTS"}
        result = subprocess.run([str(ROOT / ".githooks/pre-commit")], cwd=repo,
                                env={**env, "FACTORY_DOCKER_BIN": str(docker)},
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        run = next(json.loads(line) for line in calls.read_text().splitlines()
                   if "check" in json.loads(line)["argv"])
        reports = Path(run["reports"])
        self.assertEqual(reports.parent, Path(run["tree"]).parent)
        self.assertFalse(reports.is_relative_to(ROOT))
        self.assertFalse(reports.exists())

    def uses_docker_backend_evidence_even_when_validation_fails(self):
        (self.bin / "openspec").unlink()
        docker = self.bin / "docker"
        docker.write_text("#!/bin/sh\nexit 1\n")
        backend = self.tree / "backend"
        result = subprocess.run(
            [str(ROOT / "scripts/openspec"), "--backend-file", str(backend),
             "--tree", str(self.tree), "validate", "--all", "--strict"],
            env={**self.env, "FACTORY_OPENSPEC_BIN": "", "FACTORY_DOCKER_BIN": str(docker),
                 "PATH": f"{self.bin}:/usr/bin:/bin"},
            capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        self.assertEqual(backend.read_text().strip(), "docker")

    def uses_hardened_docker_flags_and_validates_openspec_image(self):
        (self.bin / "openspec").unlink()
        calls = Path(self.temp.name) / "openspec-docker-calls.jsonl"
        docker = self.bin / "docker"
        docker.write_text(
            "#!/usr/bin/env python3\nimport json, sys\n"
            f"with open({str(calls)!r}, 'a') as stream:\n"
            "    stream.write(json.dumps(sys.argv[1:]) + '\\n')\n")
        docker.chmod(0o755)
        result = subprocess.run(
            [str(ROOT / "scripts/openspec"), "--tree", str(self.tree),
             "validate", "--all", "--strict"],
            env={**self.env, "FACTORY_OPENSPEC_BIN": "", "FACTORY_DOCKER_BIN": str(docker),
                 "OPENSPEC_IMAGE": "factory-openspec:explicit-test-pin",
                 "PATH": f"{self.bin}:/usr/bin:/bin"},
            capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        argv = json.loads(calls.read_text().strip())
        self.assertEqual(argv[:2], ["run", "--rm"])
        self.assertIn("--pull", argv)
        self.assertIn("--network=none", argv)
        self.assertIn("--cap-drop=ALL", argv)
        self.assertIn("--security-opt", argv)
        self.assertEqual(argv[argv.index("--security-opt") + 1], "no-new-privileges:true")
        self.assertIn("factory-openspec:explicit-test-pin", argv)
        bad = subprocess.run(
            [str(ROOT / "scripts/openspec"), "--print-image"],
            env={**self.env, "OPENSPEC_IMAGE": "--privileged"},
            capture_output=True, text=True, timeout=10)
        self.assertEqual(bad.returncode, 2)
        self.assertIn("invalid OPENSPEC_IMAGE", bad.stderr)
        empty_print = subprocess.run(
            [str(ROOT / "scripts/openspec"), "--print-image"],
            env={**self.env, "OPENSPEC_IMAGE": ""},
            capture_output=True, text=True, timeout=10)
        self.assertEqual(empty_print.returncode, 2)
        self.assertIn("invalid OPENSPEC_IMAGE", empty_print.stderr)
        calls.unlink()
        empty_run = subprocess.run(
            [str(ROOT / "scripts/openspec"), "--tree", str(self.tree),
             "validate", "--all", "--strict"],
            env={**self.env, "FACTORY_OPENSPEC_BIN": "", "FACTORY_DOCKER_BIN": str(docker),
                 "OPENSPEC_IMAGE": "", "PATH": f"{self.bin}:/usr/bin:/bin"},
            capture_output=True, text=True, timeout=10)
        self.assertEqual(empty_run.returncode, 2)
        self.assertIn("invalid OPENSPEC_IMAGE", empty_run.stderr)
        self.assertFalse(calls.exists())

    def uses_same_local_daemon_for_in_container_cleanup_and_orphan_recovery(self):
        from factorylib.contract import read_contract
        from factorylib.quality import remove_owned_build
        from factorylib.readiness import Report, droid_in_image
        owner = "9" * 32
        cargo_vol = f"crust-factory-cargo-{owner}"
        target_vol = f"crust-factory-target-{owner}"
        remote_owner = "a" * 32
        remote_cargo = f"crust-factory-cargo-{remote_owner}"
        remote_target = f"crust-factory-target-{remote_owner}"
        lease_cid = "c" * 64
        remote_cid = "d" * 64
        remote_owned_cid = "e" * 64
        state_path = Path(self.temp.name) / "endpoints.json"
        state_path.write_text(json.dumps({
            "default": {"containers": {}, "volumes": {}},
            "remote": {
                "containers": {
                    remote_cid: {
                        "name": f"crust-fetch-lease-{remote_owner}-111",
                        "label": f"crust.factory.run={remote_owner}",
                        "status": "exited",
                        "volumes": [],
                    }
                },
                "volumes": {remote_cargo: {"Scope": "local"}, remote_target: {"Scope": "local"}},
            },
        }))
        log_path = Path(self.temp.name) / "endpoint-calls.jsonl"
        docker = self.bin / "docker"
        docker.write_text(f"""#!/usr/bin/env python3
import json, os, pathlib, sys
state_file = pathlib.Path({str(state_path)!r})
log_file = pathlib.Path({str(log_path)!r})
args = sys.argv[1:]
has_ctx = args[:2] == ['--context', 'default']
sub = args[2:] if has_ctx else args
if has_ctx and any(os.environ.get(k) for k in ('DOCKER_HOST', 'DOCKER_TLS_VERIFY', 'DOCKER_CERT_PATH')):
    sys.stderr.write('DOCKER_HOST/TLS cannot be set with --context default\\n')
    sys.exit(97)
endpoint = 'default' if (has_ctx and not os.environ.get('DOCKER_HOST')) else 'remote'
with log_file.open('a') as s:
    s.write(json.dumps({{'endpoint': endpoint, 'argv': args,
                        'stripped': {{k: os.environ.get(k) for k in ('DOCKER_HOST', 'DOCKER_TLS_VERIFY', 'DOCKER_CERT_PATH', 'COMPOSE_FILE', 'COMPOSE_PROFILES', 'COMPOSE_PROJECT_NAME')}}}}) + '\\n')
state = json.loads(state_file.read_text())
db = state[endpoint]
def save():
    state_file.write_text(json.dumps(state))
if sub[:2] == ['image', 'inspect']:
    sys.exit(0)
if sub[:1] == ['compose']:
    if '--env-file' not in sub or sub[sub.index('--env-file') + 1] != '/dev/null':
        sys.exit(98)
    if 'config' in sub and '--images' in sub:
        print('ghcr.io/lesserlasagna/rust-devcontainer@sha256:test')
        sys.exit(0)
    if 'run' in sub:
        sys.exit(0)
if sub[:1] == ['run'] and '/opt/droid' in sub:
    print('droid 0.0.0-fixture')
    sys.exit(0)
if sub[:2] == ['volume', 'ls']:
    for name, info in db['volumes'].items():
        print(json.dumps({{'Name': name, 'Scope': info.get('Scope', 'local')}}))
    sys.exit(0)
if sub[:2] == ['volume', 'rm']:
    targets = [a for a in sub[2:] if not a.startswith('-')]
    for name in targets:
        db['volumes'].pop(name, None)
    save()
    sys.exit(0)
if sub[:1] == ['ps']:
    vol_filter = next((sub[i + 1][7:] for i, a in enumerate(sub) if a == '--filter' and sub[i + 1].startswith('volume=')), None)
    lbl_filter = next((sub[i + 1][6:] for i, a in enumerate(sub) if a == '--filter' and sub[i + 1].startswith('label=')), None)
    status_filter = next((sub[i + 1][7:] for i, a in enumerate(sub) if a == '--filter' and sub[i + 1].startswith('status=')), None)
    for cid, info in db['containers'].items():
        if vol_filter and vol_filter not in info.get('volumes', []):
            continue
        if lbl_filter and info.get('label') != lbl_filter:
            continue
        if status_filter and info.get('status') != status_filter:
            continue
        if '--format' in sub:
            print(f"{{cid}}\\t{{info['name']}}")
        else:
            print(cid)
    sys.exit(0)
if sub[:1] == ['rm']:
    targets = [a for a in sub[1:] if not a.startswith('-')]
    for t in targets:
        for cid, info in list(db['containers'].items()):
            if cid == t or info['name'] == t:
                del db['containers'][cid]
    save()
    sys.exit(0)
sys.exit(99)
""")
        docker.chmod(0o755)
        hostile = {
            **self.env,
            "FACTORY_DOCKER_BIN": str(docker),
            "DOCKER_HOST": "tcp://remote.example:2375",
            "DOCKER_TLS_VERIFY": "1",
            "DOCKER_CERT_PATH": "/nonexistent/certs",
            "COMPOSE_FILE": "/tmp/wrong-compose.yaml",
            "COMPOSE_PROFILES": "wrong",
            "COMPOSE_PROJECT_NAME": "wrong",
            "RDC_OWNER": owner,
            "RDC_CARGO_HOME_VOLUME": cargo_vol,
            "RDC_GATE_TARGET_VOLUME": target_vol,
            "RDC_REPORTS": str(self.tree / "reports"),
        }
        hostile.pop("RUST_DEVCONTAINER", None)
        # 1. Orphan listing & lease recovery stay strictly on default with TLS/HOST/COMPOSE_* stripped.
        state = json.loads(state_path.read_text())
        state["default"]["volumes"] = {cargo_vol: {"Scope": "local"}, target_vol: {"Scope": "local"}}
        state["default"]["containers"] = {
            lease_cid: {
                "name": f"crust-fetch-lease-{owner}-222",
                "label": f"crust.factory.run={owner}",
                "status": "exited",
                "volumes": [cargo_vol],
            }
        }
        state_path.write_text(json.dumps(state))
        listing = subprocess.run(
            [sys.executable, "-B", str(ROOT / "scripts/factory-volumes"), "list"],
            env=hostile, capture_output=True, text=True, timeout=15)
        self.assertEqual(listing.returncode, 0, listing.stderr)
        self.assertEqual(listing.stdout.splitlines(), [target_vol])
        recovery = subprocess.run(
            [sys.executable, "-B", str(ROOT / "scripts/factory-volumes"),
             "cleanup", "--owner", owner, "--release-abandoned-lease"],
            env=hostile, capture_output=True, text=True, timeout=15)
        self.assertEqual(recovery.returncode, 0, recovery.stderr)
        self.assertIn(f"released crust-fetch-lease-{owner}-222", recovery.stdout)
        self.assertIn(f"removed {cargo_vol}", recovery.stdout)
        self.assertIn(f"removed {target_vol}", recovery.stdout)
        # 2. remove_owned_build cleans default build containers+volumes AND reconciles
        #    owner-labeled fallback validator containers on the inherited remote endpoint,
        #    leaving unrelated remote containers and all remote volumes intact.
        state = json.loads(state_path.read_text())
        state["default"]["volumes"] = {cargo_vol: {"Scope": "local"}, target_vol: {"Scope": "local"}}
        state["default"]["containers"] = {
            lease_cid: {
                "name": f"crust-fetch-lease-{owner}-333",
                "label": f"crust.factory.run={owner}",
                "status": "running",
                "volumes": [cargo_vol],
            }
        }
        state["remote"]["containers"][remote_owned_cid] = {
            "name": f"openspec-fallback-{owner}",
            "label": f"crust.factory.run={owner}",
            "status": "running",
            "volumes": [],
        }
        state_path.write_text(json.dumps(state))
        remove_owned_build(str(docker), owner, env=hostile)
        final_state = json.loads(state_path.read_text())
        self.assertEqual(final_state["default"], {"containers": {}, "volumes": {}})
        self.assertNotIn(remote_owned_cid, final_state["remote"]["containers"])
        self.assertIn(remote_cid, final_state["remote"]["containers"])
        self.assertEqual(set(final_state["remote"]["volumes"]), {remote_cargo, remote_target})
        recorded = [json.loads(line) for line in log_path.read_text().splitlines()]
        local_calls = [e for e in recorded if e["endpoint"] == "default"]
        remote_calls = [e for e in recorded if e["endpoint"] == "remote"]
        self.assertTrue(local_calls)
        self.assertTrue(remote_calls)
        for entry in local_calls:
            self.assertEqual(entry["argv"][:2], ["--context", "default"], entry)
            self.assertTrue(all(v is None for v in entry["stripped"].values()), entry)
        self.assertTrue(all(e["argv"][:2] != ["--context", "default"] for e in remote_calls))
        self.assertFalse(any("volume" in e["argv"] for e in remote_calls))
        # 3. Droid compatibility probe routes to the worker endpoint (remote), not local default.
        probe_log_start = len(recorded)
        report = Report("offline")
        previous_docker = os.environ.get("FACTORY_DOCKER_BIN")
        previous_droid = os.environ.get("FACTORY_DROID_BIN")
        os.environ["FACTORY_DOCKER_BIN"] = str(docker)
        os.environ["FACTORY_DROID_BIN"] = str(self.bin / "droid")
        try:
            droid_in_image(report, read_contract(self.tree), None, hostile)
        finally:
            if previous_docker is None:
                os.environ.pop("FACTORY_DOCKER_BIN", None)
            else:
                os.environ["FACTORY_DOCKER_BIN"] = previous_docker
            if previous_droid is None:
                os.environ.pop("FACTORY_DROID_BIN", None)
            else:
                os.environ["FACTORY_DROID_BIN"] = previous_droid
        self.assertEqual(report.checks[0]["state"], "passed", report.checks)
        probe_calls = [json.loads(line) for line in log_path.read_text().splitlines()][probe_log_start:]
        self.assertTrue(probe_calls)
        self.assertTrue(all(e["endpoint"] == "remote" for e in probe_calls), probe_calls)
        self.assertTrue(all(e["stripped"]["DOCKER_HOST"] == "tcp://remote.example:2375" for e in probe_calls))

    def uses_isolated_scratch_dir_for_check_rust_lsp_stderr(self):
        tmp_base = Path(self.temp.name) / "lsp-tmp"
        tmp_base.mkdir(mode=0o700)
        victim = Path(self.temp.name) / "outside-victim.txt"
        victim.write_text("KEEP-ME\n")
        for case in ("dir", "symlink"):
            proj = Path(self.temp.name) / f"lsp-proj-{case}"
            (proj / "scripts").mkdir(parents=True)
            shutil.copy2(ROOT / "scripts/check-rust-lsp", proj / "scripts/check-rust-lsp")
            (proj / "lib.rs").write_text("pub fn demo() {}\n")
            if case == "dir":
                (proj / "stderr.log").mkdir()
                (proj / "stderr.log" / "sentinel").write_text("inside-dir\n")
            else:
                (proj / "stderr.log").symlink_to(victim)
            obs = Path(self.temp.name) / f"lsp-obs-{case}.txt"
            fake = proj / "scripts/rust-lsp"
            fake.write_text(
                "#!/usr/bin/env bash\n"
                "set -euo pipefail\n"
                "here=$(cd \"$(dirname \"$0\")/..\" && pwd)\n"
                "scratch=$(dirname \"$here\")\n"
                f"printf 'scratch_mode=%s copy_mode=%s\\n' \"$(stat -c %a \"$scratch\")\" \"$(stat -c %a \"$here\")\" > '{obs}'\n"
                "printf 'isolated-stderr-line\\n' >&2\n"
                "exit 1\n"
            )
            fake.chmod(0o755)
            proj.chmod(0o755)
            res = subprocess.run(
                [str(proj / "scripts/check-rust-lsp"), "demo", "lib.rs"],
                env={**self.env, "TMPDIR": str(tmp_base)},
                capture_output=True, text=True, timeout=15)
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("isolated-stderr-line", res.stderr)
            self.assertEqual(obs.read_text().strip(), "scratch_mode=700 copy_mode=700")
            self.assertEqual(victim.read_text(), "KEEP-ME\n")
            self.assertEqual(list(tmp_base.iterdir()), [])


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FactoryReadinessTests(name) for name in dir(FactoryReadinessTests)
        if name.startswith(("reports_", "blocks_", "rejects_", "uses_"))
    )


if __name__ == "__main__":
    unittest.main()
