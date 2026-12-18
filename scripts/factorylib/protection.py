"""Effective protected-main delivery policy shared by readiness and delivery."""

# Rule types that cannot reject a fast-forward two-parent merge commit pushed to an existing main.
NON_BLOCKING_PUSH_RULES = frozenset({"deletion", "non_fast_forward", "creation"})


def validated_connection(connection, label):
    """Validate a bounded GraphQL connection and return its dict nodes; fail closed otherwise."""
    if not isinstance(connection, dict):
        raise ValueError(f"{label} readback is malformed")
    page = connection.get("pageInfo")
    nodes = connection.get("nodes")
    if not isinstance(page, dict) or page.get("hasNextPage") is not False or not isinstance(nodes, list):
        raise ValueError(f"{label} readback exceeds its bound or is malformed")
    if any(not isinstance(node, dict) for node in nodes):
        raise ValueError(f"{label} node is malformed")
    return nodes


def classic_protection_selection(extra_fields=""):
    """Shared GraphQL selection for the effective classic branchProtectionRule on refs/heads/main."""
    extra = f" {extra_fields.strip()}" if extra_fields.strip() else ""
    return (
        'ref(qualifiedName:"refs/heads/main"){name branchProtectionRule{pattern '
        "requiresApprovingReviews requiredApprovingReviewCount "
        "requiresCodeOwnerReviews requireLastPushApproval requiresCommitSignatures"
        f"{extra}}}}}")


def main_classic_rules(ref):
    """Return the effective classic protection rule for main as a 0- or 1-element list; fail closed."""
    if not isinstance(ref, dict) or ref.get("name") != "main":
        raise ValueError("classic branch protection main ref readback is missing or malformed")
    if "branchProtectionRule" not in ref:
        raise ValueError("classic branch protection readback is malformed")
    rule = ref["branchProtectionRule"]
    if rule is None:
        return []
    if not isinstance(rule, dict):
        raise ValueError("classic branch protection rule is malformed")
    return [rule]


def classic_approval_policy(rule):
    """Return (requires_approval, requires_last_push, min_approvals) for one classic rule."""
    count = rule.get("requiredApprovingReviewCount") or 0
    requires_last_push = rule.get("requireLastPushApproval") is True
    requires_approval = any((
        rule.get("requiresApprovingReviews") is True,
        count > 0,
        rule.get("requiresCodeOwnerReviews") is True,
        requires_last_push,
    ))
    return requires_approval, requires_last_push, max(count, 1 if requires_approval else 0)


def classic_blocks_beyond_push_allowlist(rule):
    """True when a classic rule restricts a direct two-parent push beyond pushAllowances."""
    return any((
        rule.get("lockBranch") is True,
        classic_approval_policy(rule)[0],
        rule.get("requiresLinearHistory") is True,
        rule.get("requiresStatusChecks") is True,
        rule.get("requiresCommitSignatures") is True,
        rule.get("requiresConversationResolution") is True,
        rule.get("requiresDeployments") is True,
    ))


def classic_blocks_direct_push(rule):
    """True when a classic branch protection rule restricts a direct two-parent merge push."""
    return classic_blocks_beyond_push_allowlist(rule) or rule.get("restrictsPushes") is True


def approval_requirements(rules, classic_rules):
    """Return (requires_approval, requires_last_push, min_approvals) across rulesets and classic rules."""
    requires_approval = False
    requires_last_push = False
    min_approvals = 0
    for rule in rules:
        if rule.get("type") != "pull_request":
            continue
        params = rule.get("parameters") or {}
        count = params.get("required_approving_review_count") or 0
        if count > 0:
            requires_approval = True
            min_approvals = max(min_approvals, count)
        if params.get("require_code_owner_review") is True:
            requires_approval = True
        if params.get("required_reviewers"):
            requires_approval = True
        if params.get("require_last_push_approval") is True:
            requires_approval = True
            requires_last_push = True
    for rule in classic_rules:
        classic_approval, classic_last_push, classic_count = classic_approval_policy(rule)
        if classic_approval:
            requires_approval = True
        if classic_last_push:
            requires_last_push = True
        min_approvals = max(min_approvals, classic_count)
    if requires_approval and min_approvals < 1:
        min_approvals = 1
    return requires_approval, requires_last_push, min_approvals


def required_checks(rules):
    """Return main's required checks when the combined rules permit protected immediate atomic delivery.

    GitHub enforces every matching rule, so freshness, the gate, and thread resolution may each
    come from a different rule. Delivery pushes a local two-parent merge commit rather than using
    GitHub's squash API, so squash merging is not required.
    """
    if not isinstance(rules, list):
        raise ValueError("branch rules readback is malformed")
    if any(rule.get("type") == "merge_queue" for rule in rules):
        raise ValueError("protected merge queue prevents immediate atomic delivery")
    pulls = [rule.get("parameters") or {} for rule in rules if rule.get("type") == "pull_request"]
    checks = [rule.get("parameters") or {} for rule in rules
              if rule.get("type") == "required_status_checks"]
    if not any(params.get("required_review_thread_resolution") for params in pulls):
        raise ValueError("protected review-thread resolution is missing")
    if not any(params.get("strict_required_status_checks_policy") for params in checks):
        raise ValueError("protected branch-freshness policy is missing")
    contexts = [item for params in checks for item in params.get("required_status_checks", [])]
    if not any(item.get("context") == "gate" for item in contexts):
        raise ValueError("protected gate check is missing")
    return contexts
