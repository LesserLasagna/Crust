"""Readiness behavior through its non-mutating public CLI."""

import base64
import json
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
                    "FACTORY_PREFLIGHT_CMD": str(preflight),
                    "FACTORY_OPENSPEC_BIN": str(self.bin / "openspec")}

    def write_fake_docker(self, calls_path=None, allow_image_inspect=False, smoke_output=None, smoke_fail=False):
        script = self.bin / "docker"
        script.write_text(f"""#!/usr/bin/env python3
import json, os, pathlib, sys, uuid
root = pathlib.Path({str(self.bin)!r})
args = sys.argv[1:]
calls = {str(calls_path) if calls_path else ''!r}
if calls:
    with open(calls, 'a') as stream:
        stream.write('\\n'.join(args) + '\\n--\\n')
mode = (root/'broker-mode').read_text().strip() if (root/'broker-mode').exists() else ''
cfile = root/'containers.json'
nfile = root/'networks.json'
def load_map(p):
    return json.loads(p.read_text()) if p.exists() else {{}}
def save_map(p, d):
    p.write_text(json.dumps(d))
def label_of(argv):
    for i, a in enumerate(argv):
        if a == '--label' and i + 1 < len(argv) and argv[i + 1].startswith('crust.factory.run='):
            return argv[i + 1]
    return ''
if args[:2] == ['image', 'inspect'] and {bool(allow_image_inspect)!r}:
    sys.exit(0)
if '--mount' in args and any('target=/pki' in a for a in args):
    mounts = [args[i+1] for i, a in enumerate(args) if a == '--mount']
    pm = next(m for m in mounts if 'target=/pki' in m)
    pki = pathlib.Path(pm.split('source=', 1)[1].split(',', 1)[0])
    (pki/'ca.pem').write_text('fake-ca-cert\\n')
    (pki/'server.key').write_text('fake-server-key\\n')
    (pki/'server.pem').write_text('fake-server-cert\\n')
    sys.exit(0)
if args[:2] == ['network', 'create']:
    if mode == 'net-fail':
        sys.exit(1)
    nets = load_map(nfile)
    nid = uuid.uuid4().hex[:12]
    nets[nid] = {{'name': args[-1], 'label': label_of(args)}}
    save_map(nfile, nets)
    print(nid)
    sys.exit(0)
if args[:2] == ['network', 'inspect']:
    if args[-1] == 'bridge':
        print(json.dumps([{{'IPAM': {{'Config': [{{'Gateway': '172.17.0.1'}}]}}}}]))
    elif mode == 'not-internal':
        print(json.dumps([{{'Internal': False, 'EnableIPv6': False, 'Options': {{'com.docker.network.bridge.inhibit_ipv4': 'true'}}, 'IPAM': {{'Config': []}}}}]))
    elif mode == 'host-exposed':
        print(json.dumps([{{'Internal': True, 'EnableIPv6': False, 'Options': {{}}, 'IPAM': {{'Config': []}}}}]))
    elif mode == 'has-gateway':
        print(json.dumps([{{'Internal': True, 'EnableIPv6': False, 'Options': {{'com.docker.network.bridge.inhibit_ipv4': 'true'}}, 'IPAM': {{'Config': [{{'Gateway': '172.25.0.1'}}]}}}}]))
    else:
        print(json.dumps([{{'Internal': True, 'EnableIPv6': False, 'Options': {{'com.docker.network.bridge.inhibit_ipv4': 'true'}}, 'IPAM': {{'Config': [{{'Subnet': '172.30.0.0/16'}}]}}}}]))
    sys.exit(0)
if args[:2] == ['network', 'ls']:
    flt = args[args.index('--filter')+1] if '--filter' in args else ''
    lbl = flt[6:] if flt.startswith('label=') else ''
    for nid, info in load_map(nfile).items():
        if not lbl or info.get('label') == lbl:
            print(nid)
    sys.exit(0)
if args[:2] == ['network', 'connect']:
    net_name, cname = args[-2], args[-1]
    ctrs = load_map(cfile)
    for info in ctrs.values():
        if info.get('name') == cname and net_name not in info['networks']:
            info['networks'].append(net_name)
    save_map(cfile, ctrs)
    sys.exit(0)
if args[:2] == ['network', 'rm']:
    if mode == 'net-rm-fail':
        sys.exit(1)
    target = args[2]
    nets = load_map(nfile)
    nid = target if target in nets else next((k for k, v in nets.items() if v['name'] == target), None)
    if nid is None:
        sys.exit(1)
    net_name = nets[nid]['name']
    if any(net_name in info.get('networks', []) for info in load_map(cfile).values()):
        sys.exit(1)
    del nets[nid]
    save_map(nfile, nets)
    sys.exit(0)
if args and args[0] == 'create':
    mounts = [args[i+1] for i, a in enumerate(args) if a == '--mount']
    sm = next((m for m in mounts if 'target=/run/factory-broker-state' in m), '')
    sd = sm.split('source=', 1)[1].split(',', 1)[0] if sm else ''
    cname = args[args.index('--name')+1]
    (root/('state-' + cname)).write_text(sd)
    if mode == 'create-fail':
        sys.exit(1)
    ctrs = load_map(cfile)
    cid = uuid.uuid4().hex[:12]
    ctrs[cid] = {{'name': cname, 'label': label_of(args), 'networks': []}}
    save_map(cfile, ctrs)
    print(cid)
    sys.exit(0)
if args and args[0] == 'start':
    if mode == 'start-fail':
        sys.exit(1)
    sf = root/('state-' + args[1])
    if sf.exists() and sf.read_text():
        (pathlib.Path(sf.read_text())/'ready').write_text('ready\\n')
    sys.exit(0)
if args[:1] == ['ps']:
    flt = args[args.index('--filter')+1] if '--filter' in args else ''
    lbl = flt[6:] if flt.startswith('label=') else ''
    for cid, info in load_map(cfile).items():
        if not lbl or info.get('label') == lbl:
            print(cid)
    sys.exit(0)
if args[:2] == ['rm', '--force']:
    targets = [a for a in args[1:] if not a.startswith('-')]
    ctrs = load_map(cfile)
    for k in list(ctrs):
        if k in targets or ctrs[k].get('name') in targets:
            del ctrs[k]
    save_map(cfile, ctrs)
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
        try:
            result = self.readiness("--offline")
            checks = self.assert_ready(result)
            self.assertEqual(checks["worker-inference-isolation"]["state"], "passed")
            self.assertTrue(checks["worker-inference-isolation"]["required"])
            self.assertNotIn("fk-secret-test-value", result.stdout + result.stderr)
            self.assertEqual(json.loads((self.bin / "containers.json").read_text()), {})
            self.assertEqual(json.loads((self.bin / "networks.json").read_text()), {})
            for mode in ("net-fail", "not-internal", "host-exposed", "has-gateway",
                         "create-fail", "start-fail", "probe-fail", "net-rm-fail"):
                with self.subTest(mode=mode):
                    (self.bin / "broker-mode").write_text(mode)
                    failed = self.readiness("--offline")
                    self.assertEqual(self.blockers(failed), {"worker-inference-isolation"})
                    self.assertNotIn("fk-secret-test-value", failed.stdout + failed.stderr)
            (self.bin / "broker-mode").unlink()
        finally:
            self.env["PATH"] = saved_path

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
        old = "d4b21af89652e5c9159d38c82bede1ab7640d4fb7d475b76ffb0a99cf0478d8b"
        for path in (self.tree / ".kit-image-digest",
                     self.tree / ".devcontainer/compose.yaml",
                     self.tree / "factory/runners/rust-devcontainer.yaml"):
            path.write_text(path.read_text().replace(old, "a" * 64))
        self.env.pop("FACTORY_PREFLIGHT_CMD")
        result = self.readiness("--offline")
        checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
        self.assertEqual(checks["manifest"]["state"], "passed")
        self.assertEqual(checks["preflight"]["state"], "blocked")
        self.assertIn("image", checks["preflight"]["evidence"])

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
        runner.write_text(runner.read_text().replace("d4b21af8", "aaaaaaaa"))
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
        state = json.dumps({"head": head, "securityReviewedHead": head, "findings": []})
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
            "repos/LesserLasagna/Crust/actions/runs/7/jobs?per_page=100": {
                "jobs": [{"status":"completed", "conclusion":"success", "steps":[
                    {"name":name, "status":"completed", "conclusion":"success"} for name in (
                        "Run Droid Auto Review", "Verify the pinned review environment")]}]},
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
            ("repos/LesserLasagna/Crust/actions/runs/7/jobs?per_page=100",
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
            "if args[:1] == ['compose'] and 'config' in args: print('fixture-image')\n"
            "elif args[:1] == ['compose'] and 'run' in args: print('preflight: ready')\n"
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
            "if args[0] == 'compose' and 'config' in args: print('fixture-image')\n"
            "elif args[0] == 'compose' and 'run' in args: print('preflight: ready')\n")
        self.env.pop("FACTORY_PREFLIGHT_CMD")
        for _ in range(2):
            result = self.readiness("--offline")
            checks = {check["id"]: check for check in json.loads(result.stdout)["checks"]}
            self.assertEqual(checks["preflight"]["state"], "passed", result.stdout)
        values = list(map(json.loads, calls.read_text().splitlines()))
        gates = [v for v in values if v["argv"][0] == "compose" and "preflight" in v["argv"]]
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
            self.assertTrue(any(v["argv"] == ["volume", "rm", "--force",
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
            "if args[0] == 'compose' and 'config' in args: print('fixture-image')\n"
            "elif args[0] == 'compose' and 'run' in args and 'preflight' in args:\n"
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
        gate = next(v for v in values if v["argv"][0] == "compose" and "preflight" in v["argv"])
        self.assertNotIn("RDC_IMAGE", gate["env"])
        owner = gate["env"]["RDC_OWNER"]
        self.assertIn(["volume", "rm", "--force", "crust-factory-cargo-" + owner,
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


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(
        FactoryReadinessTests(name) for name in dir(FactoryReadinessTests)
        if name.startswith(("reports_", "blocks_", "rejects_", "uses_"))
    )


if __name__ == "__main__":
    unittest.main()
