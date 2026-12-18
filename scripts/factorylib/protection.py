"""Effective protected-main delivery policy shared by readiness and delivery."""

# Rule types that cannot reject a fast-forward two-parent merge commit pushed to an existing main.
NON_BLOCKING_PUSH_RULES = frozenset({"deletion", "non_fast_forward", "creation"})


def classic_protection_selection(extra_fields=""):
    """Shared GraphQL selection for classic branchProtectionRules matching main."""
    extra = f" {extra_fields.strip()}" if extra_fields.strip() else ""
    return (
        "branchProtectionRules(first:50){pageInfo{hasNextPage}nodes{pattern "
        "requiresApprovingReviews requiredApprovingReviewCount "
        "requiresCodeOwnerReviews requireLastPushApproval requiresCommitSignatures"
        f"{extra} "
        "matchingRefs(first:100){pageInfo{hasNextPage}nodes{name}}}}")


def matching_classic_rules(connection):
    """Return classic branch protection rules matching main; fail closed if truncated or malformed."""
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
        if "main" in names or node.get("pattern") == "main":
            matched.append(node)
    return matched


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
    if not pulls or not checks:
        raise ValueError("required protected delivery rules missing")
    if not any(value.get("required_review_thread_resolution") is True for value in pulls):
        raise ValueError("resolved review threads are not required")
    if not any(value.get("strict_required_status_checks_policy") is True for value in checks):
        raise ValueError("up-to-date required checks are not enforced")
    required = [check for value in checks for check in value.get("required_status_checks", [])]
    if not any(check.get("context") == "gate" for check in required):
        raise ValueError("protected delivery is missing the required gate")
    return required
