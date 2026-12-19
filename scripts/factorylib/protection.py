"""Effective protected-main delivery policy shared by readiness and delivery."""


def required_checks(rules):
    """Return main's required checks when the combined rules permit protected squash delivery.

    GitHub enforces every matching rule, so freshness, the gate and thread resolution may each
    come from a different rule; only squash must be allowed by all of them.
    """
    if not isinstance(rules, list):
        raise ValueError("branch rules readback is malformed")
    if any(rule.get("type") == "merge_queue" for rule in rules):
        raise ValueError("protected merge queue prevents immediate squash delivery")
    pulls = [rule.get("parameters") or {} for rule in rules if rule.get("type") == "pull_request"]
    checks = [rule.get("parameters") or {} for rule in rules
              if rule.get("type") == "required_status_checks"]
    if not pulls or not checks:
        raise ValueError("required protected delivery rules missing")
    if any("squash" not in value.get("allowed_merge_methods", []) for value in pulls):
        raise ValueError("protected squash merging is not allowed")
    if not any(value.get("required_review_thread_resolution") is True for value in pulls):
        raise ValueError("resolved review threads are not required")
    if not any(value.get("strict_required_status_checks_policy") is True for value in checks):
        raise ValueError("up-to-date required checks are not enforced")
    required = [check for value in checks for check in value.get("required_status_checks", [])]
    if not any(check.get("context") == "gate" for check in required):
        raise ValueError("protected delivery is missing the required gate")
    return required
