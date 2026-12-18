"""Effective protected-main delivery policy shared by readiness and delivery."""

# Rule types that cannot reject a fast-forward two-parent merge commit pushed to an existing main.
NON_BLOCKING_PUSH_RULES = frozenset({"deletion", "non_fast_forward", "creation"})


def matching_classic_rules(connection, branch="main"):
    """Return classic branch protection rules matching branch; fail closed if truncated or malformed."""
    if not isinstance(connection, dict):
        raise ValueError("classic branch protection readback is malformed")
    page = connection.get("pageInfo")
    nodes = connection.get("nodes")
    if not isinstance(page, dict) or page.get("hasNextPage") is not False or not isinstance(nodes, list):
        raise ValueError("classic branch protection readback exceeds its bound or is malformed")
    matched = []
    for node in nodes:
        if not isinstance(node, dict):
            raise ValueError("classic branch protection rule is malformed")
        refs = node.get("matchingRefs")
        if not isinstance(refs, dict):
            raise ValueError("classic branch protection matchingRefs readback is malformed")
        ref_page = refs.get("pageInfo")
        ref_nodes = refs.get("nodes")
        if (not isinstance(ref_page, dict) or ref_page.get("hasNextPage") is not False
                or not isinstance(ref_nodes, list)):
            raise ValueError("classic branch protection matchingRefs readback exceeds its bound")
        names = {entry.get("name") for entry in ref_nodes if isinstance(entry, dict)}
        if branch in names or node.get("pattern") == branch:
            matched.append(node)
    return matched


def classic_blocks_direct_push(rule):
    """True when a classic branch protection rule restricts a direct two-parent merge push."""
    return any((
        rule.get("requiresApprovingReviews") is True,
        (rule.get("requiredApprovingReviewCount") or 0) > 0,
        rule.get("requiresCodeOwnerReviews") is True,
        rule.get("requireLastPushApproval") is True,
        rule.get("requiresLinearHistory") is True,
        rule.get("restrictsPushes") is True,
        rule.get("requiresStatusChecks") is True,
        rule.get("requiresCommitSignatures") is True,
        rule.get("requiresConversationResolution") is True,
        rule.get("requiresDeployments") is True,
    ))


def approval_requirements(rules, classic_rules=()):
    """Return (requires_approval, requires_last_push_approval) across rulesets and classic rules."""
    requires_approval = False
    requires_last_push = False
    for rule in rules:
        if rule.get("type") != "pull_request":
            continue
        params = rule.get("parameters") or {}
        if (params.get("required_approving_review_count") or 0) > 0:
            requires_approval = True
        if params.get("require_code_owner_review") is True:
            requires_approval = True
        if params.get("required_reviewers"):
            requires_approval = True
        if params.get("require_last_push_approval") is True:
            requires_approval = True
            requires_last_push = True
    for rule in classic_rules:
        if (rule.get("requiresApprovingReviews") is True
                or (rule.get("requiredApprovingReviewCount") or 0) > 0
                or rule.get("requiresCodeOwnerReviews") is True):
            requires_approval = True
        if rule.get("requireLastPushApproval") is True:
            requires_approval = True
            requires_last_push = True
    return requires_approval, requires_last_push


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
