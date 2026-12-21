"""Read the literal manifest subset used by this repository, not generic YAML."""

import json
from pathlib import Path
import re


STAGES = ["triage", "spec", "implement", "score", "handoff"]
# The controller derives these decisions itself, so the manifest may only restate them.
TRANSITIONS = {
    "spec": [("spec", "Gate returned 'revise' or `scripts/factory-intake` exited non-zero."),
             ("implement", "Gate returned 'approved' (`scripts/factory-intake <change-name>` exited 0).")],
    "score": [("implement", "Either scorer returned revise or block (score < 0.8)."),
              ("handoff", "All scorers returned approve (score >= 0.8).")],
}


def literal_manifest(path):
    lines = []
    source = path.read_text().splitlines()
    index = 0
    while index < len(source):
        number, raw = index + 1, source[index]
        index += 1
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        indent = len(raw) - len(raw.lstrip(" "))
        if "\t" in raw or indent % 2:
            raise ValueError(f"{path.name}:{number}: unsupported indentation")
        value = raw.strip()
        if re.fullmatch(r"[A-Za-z][A-Za-z0-9_-]*: >-", value):
            folded = []
            while index < len(source):
                continuation = source[index]
                depth = len(continuation) - len(continuation.lstrip(" "))
                if not continuation.strip() or depth <= indent:
                    break
                if "\t" in continuation or depth != indent + 2:
                    raise ValueError(f"{path.name}:{index + 1}: unsupported folded indentation")
                folded.append(continuation.strip())
                index += 1
            if not folded:
                raise ValueError(f"{path.name}:{number}: missing folded literal")
            value = value[:-2] + json.dumps(" ".join(folded))
        if value.startswith("- ") and re.match(r"[\w-]+: ", value[2:]):
            lines.extend([(indent, "-", number), (indent + 2, value[2:], number)])
        else:
            lines.append((indent, value, number))

    def scalar(value, number):
        if value.startswith('"'):
            try:
                result = json.loads(value)
            except ValueError as error:
                raise ValueError(f"{path.name}:{number}: unsupported quoted literal") from error
            if not isinstance(result, str):
                raise ValueError("manifest literals must be strings")
            return result
        if not value or value[0] in "'&*!>|[{%" or " #" in value or ": " in value:
            if not value.startswith("file: "):
                raise ValueError(f"{path.name}:{number}: unsupported manifest syntax")
        if value in ("null", "true", "false", "~") or value.startswith(("---", "...")):
            raise ValueError(f"{path.name}:{number}: unsupported manifest syntax")
        return value

    def block(index, indent):
        sequence = lines[index][1] == "-" or lines[index][1].startswith("- ")
        result = [] if sequence else {}
        while index < len(lines) and lines[index][0] == indent:
            _, value, number = lines[index]
            index += 1
            if sequence:
                if value != "-" and not value.startswith("- "):
                    raise ValueError(f"{path.name}:{number}: mixed literal block")
                key, tail = None, value[2:] if value != "-" else ""
            else:
                match = re.fullmatch(r"([A-Za-z][A-Za-z0-9_-]*):(?: (.+))?", value)
                if not match:
                    raise ValueError(f"{path.name}:{number}: unsupported mapping")
                key, tail = match.groups()
                if key in result:
                    raise ValueError(f"{path.name}:{number}: duplicate field {key}")
            if tail:
                parsed = scalar(tail, number)
            elif index < len(lines) and lines[index][0] == indent + 2:
                parsed, index = block(index, indent + 2)
            else:
                raise ValueError(f"{path.name}:{number}: missing literal block")
            if sequence:
                result.append(parsed)
            else:
                result[key] = parsed
        if index < len(lines) and lines[index][0] > indent:
            raise ValueError(f"{path.name}:{lines[index][2]}: unsupported nesting")
        return result, index

    if not lines or lines[0][0] != 0:
        raise ValueError("missing root manifest")
    result, end = block(0, 0)
    if end != len(lines) or not isinstance(result, dict):
        raise ValueError("unsupported root manifest")
    return result


def read_contract(tree):
    tree = Path(tree).resolve()
    factory = tree / "factory"
    if not factory.resolve().is_relative_to(tree):
        raise ValueError("factory directory escapes repository")
    manifest = literal_manifest(reference(factory, "factory.yaml"))
    fields(manifest, {"schemaVersion", "name", "description", "codeForges",
                      "repositories", "workerDefaults", "scorerDefaults",
                      "blueprint", "board"})
    if manifest["schemaVersion"] != "0.1" or manifest["codeForges"] != ["github"]:
        raise ValueError("unsupported factory version or code forge")
    if len(manifest["repositories"]) != 1:
        raise ValueError("exactly one repository is required")
    repository = manifest["repositories"][0]
    fields(repository, {"owner", "name"})
    if any(not re.fullmatch(r"[A-Za-z0-9_.-]+", value)
           for value in repository.values()):
        raise ValueError("invalid repository identity")
    runners = []
    for key in ("workerDefaults", "scorerDefaults"):
        fields(manifest[key], {"runner"})
        runners.append(manifest[key]["runner"])
    if runners != ["rust-devcontainer", "rust-devcontainer"]:
        raise ValueError("unsupported runner defaults")
    runner = literal_manifest(reference(factory, "runners/rust-devcontainer.yaml"))
    fields(runner, {"platform", "compute", "environment", "setup"})
    fields(runner["platform"], {"os", "arch"})
    fields(runner["compute"], {"sizing"})
    fields(runner["environment"], {"containerImage"})
    if runner["platform"] != {"os": "linux", "arch": "x86_64"}:
        raise ValueError("unsupported runner platform")
    if runner["setup"] != ["scripts/in-container just preflight"]:
        raise ValueError("unsupported runner setup")
    pins = dict(line.split("=", 1) for line in (tree / ".kit-image-digest").read_text().splitlines()
                if line and not line.startswith("#"))
    image = f"{pins['image']}@{pins['digest']}"
    if not re.fullmatch(r"ghcr.io/lesserlasagna/rust-devcontainer@sha256:[a-f0-9]{64}", image):
        raise ValueError("invalid pinned runner image")
    if runner["environment"]["containerImage"] != image:
        raise ValueError("runner containerImage does not match kit pin")
    expected_runner = f"${{RDC_IMAGE:-{image}}}"
    e2e_pattern = r"\$\{E2E_IMAGE:-mcr\.microsoft\.com/playwright:v[0-9]+\.[0-9]+\.[0-9]+-[a-z0-9-]+\}"
    top_section = None
    service_name = None
    x_image_values = []
    service_images = []
    for raw in (tree / ".devcontainer/compose.yaml").read_text().splitlines():
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        indent = len(raw) - len(raw.lstrip(" "))
        if indent == 0 and ":" in raw:
            top_section = raw.split(":", 1)[0].strip()
            service_name = None
            continue
        if top_section == "services" and indent == 2 and ":" in stripped:
            service_name = stripped.split(":", 1)[0].strip()
            continue
        if re.match(r"^\s+image:\s", raw):
            value = raw.split(":", 1)[1].strip()
            if top_section == "x-image":
                x_image_values.append(value)
            elif top_section == "services" and service_name:
                service_images.append((service_name, value))
            else:
                raise ValueError("compose image does not match kit pin")
    if x_image_values != [expected_runner]:
        raise ValueError("compose image does not match kit pin")
    for svc, value in service_images:
        if svc == "e2e":
            if not re.fullmatch(e2e_pattern, value):
                raise ValueError("compose image does not match kit pin")
        elif value != expected_runner:
            raise ValueError("compose image does not match kit pin")
    blueprint = manifest["blueprint"]
    fields(blueprint, {"worker", "start", "stages"})
    fields(blueprint["start"], {"to"})
    if blueprint["start"]["to"] != "triage":
        raise ValueError("blueprint must start at triage")
    reference(factory, f"workers/{identifier(blueprint['worker'])}/worker.md")
    if not isinstance(blueprint["stages"], dict):
        raise ValueError("blueprint stages must be a mapping")
    stages = list(blueprint["stages"])
    if stages != STAGES:
        raise ValueError("stage mapping must be triage -> spec -> implement -> score -> handoff")
    prompts = {}
    for stage, config in blueprint["stages"].items():
        required = {"worker", "outputs", "prompt"}
        if stage != "triage":
            required.add("inputs")
        if stage != "handoff":
            required.add("to")
        if stage in ("spec", "handoff"):
            required.add("gates")
        fields(config, required)
        reference(factory, f"workers/{identifier(config['worker'])}/worker.md")
        prompt = config["prompt"]
        if not isinstance(prompt, str) or not prompt.startswith("file: "):
            raise ValueError(f"{stage}: requires a file prompt")
        reference(factory, prompt[6:])
        prompts[stage] = prompt[6:]
        if stage == "spec":
            fields(config["gates"], {"openspec_valid"})
            fields(config["gates"]["openspec_valid"], {"when", "prompt", "outputs"})
        if stage == "handoff":
            fields(config["gates"], {"independent_review"})
            fields(config["gates"]["independent_review"], {"when", "prompt", "outputs"})
        if stage in TRANSITIONS:
            transitions = config["to"]
            if not isinstance(transitions, list) or len(transitions) != 2:
                raise ValueError(f"{stage}: invalid transitions")
            for transition in transitions:
                fields(transition, {"stage", "when"})
            if [(t["stage"], t["when"]) for t in transitions] != TRANSITIONS[stage]:
                raise ValueError(f"{stage}: unsupported transition targets or conditions")
        elif stage != "handoff" and config["to"] != STAGES[STAGES.index(stage) + 1]:
            raise ValueError(f"{stage}: invalid transition target")
    fields(manifest["board"], {"projectNumber", "triggerLabel", "maxInFlight",
                               "prDefaultState", "stages"})
    board = manifest["board"]
    if board["maxInFlight"] != "1" or board["prDefaultState"] != "ready":
        raise ValueError("delivery requires WIP=1 and ready PRs by default")
    if board["triggerLabel"] != "feature-pipeline" or board["projectNumber"] != "4":
        raise ValueError("unsupported project or trigger label")
    if board["stages"] != {stage: f"stage:{stage}" for stage in STAGES + ["done", "blocked"]}:
        raise ValueError("board stage mapping does not match execution contract")
    scorers = ["code-quality", "spec-conformance"]
    for scorer in scorers:
        reference(factory, f"scorers/{scorer}/scorer.md")
    policy = read_policy(reference(factory, "runtime-policy.json"))
    return {"repository": f"{repository['owner']}/{repository['name']}",
            "stages": stages, "prompts": prompts, "scorers": scorers,
            "project": 4, "image": image, "policy": policy}


def fields(value, expected):
    if not isinstance(value, dict) or set(value) != expected:
        raise ValueError(f"missing or unsupported fields; required: {', '.join(sorted(expected))}")


def identifier(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-z][a-z0-9-]*", value):
        raise ValueError("unsupported reference identifier")
    return value


def reference(factory, name):
    path = (factory / name).resolve()
    if not path.is_relative_to(factory.resolve()) or not path.is_file():
        raise ValueError(f"missing or escaped factory reference: {name}")
    return path


def unique_object(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError(f"duplicate JSON field: {key}")
        value[key] = item
    return value


def read_policy(path):
    policy = json.loads(path.read_text(), object_pairs_hook=unique_object)
    fields(policy, {"version", "delivery", "revision_attempts", "main_refresh_attempts",
                    "external_wait_seconds", "worker_seconds", "total_seconds"})
    if type(policy["version"]) is not int or policy["version"] != 1:
        raise ValueError("unsupported runtime policy version")
    if policy["delivery"] != "protected-two-pr-atomic":
        raise ValueError("unsupported delivery policy")
    for field in ("revision_attempts", "main_refresh_attempts"):
        if type(policy[field]) is not int or not 1 <= policy[field] <= 3:
            raise ValueError(f"{field}: requires an integer within [1,3]")
    for field in ("external_wait_seconds", "worker_seconds", "total_seconds"):
        limit = 3480 if field == "total_seconds" else 600
        if type(policy[field]) is not int or not 1 <= policy[field] <= limit:
            raise ValueError(f"{field}: requires an integer within [1,{limit}]")
        if policy[field] > policy["total_seconds"]:
            raise ValueError(f"{field}: exceeds total deadline")
    return policy
