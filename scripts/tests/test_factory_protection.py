"""Readiness and delivery share one effective branch-protection policy."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from factorylib.protection import (approval_requirements, classic_blocks_direct_push,  # noqa: E402
                                   matching_classic_rules, required_checks)

PULL = {"type": "pull_request", "parameters": {"required_review_thread_resolution": True,
                                               "allowed_merge_methods": ["squash"]}}
FRESH = {"type": "required_status_checks", "parameters": {
    "strict_required_status_checks_policy": True, "required_status_checks": []}}
GATE = {"type": "required_status_checks", "parameters": {
    "strict_required_status_checks_policy": False, "required_status_checks": [{"context": "gate"}]}}


class FactoryProtectionTests(unittest.TestCase):
    def accepts_freshness_and_gate_split_across_rules(self):
        self.assertEqual(required_checks([PULL, FRESH, GATE]), [{"context": "gate"}])

    def rejects_missing_squash_freshness_gate_or_thread_resolution(self):
        merge_only = {"type": "pull_request", "parameters": {
            "required_review_thread_resolution": True, "allowed_merge_methods": ["merge"]}}
        unresolved = {"type": "pull_request", "parameters": {"allowed_merge_methods": ["squash"]}}
        for rules in ([PULL, GATE], [PULL, FRESH], [FRESH, GATE], [PULL, merge_only, FRESH, GATE],
                      [unresolved, FRESH, GATE], {}):
            with self.subTest(rules=rules), self.assertRaises(ValueError):
                required_checks(rules)


    def rejects_required_merge_queue_for_immediate_squash_delivery(self):
        queue = {"type": "merge_queue", "parameters": {}}
        with self.assertRaisesRegex(ValueError, "merge queue"):
            required_checks([PULL, FRESH, GATE, queue])

    def accepts_classic_rule_matching_and_detects_approval_requirements(self):
        conn = {"pageInfo": {"hasNextPage": False}, "nodes": [
            {"pattern": "release/*", "requiresApprovingReviews": True, "requiredApprovingReviewCount": 1,
             "requiresCodeOwnerReviews": False, "requireLastPushApproval": False,
             "matchingRefs": {"pageInfo": {"hasNextPage": False}, "nodes": [{"name": "release/v1"}]}},
            {"pattern": "main", "requiresApprovingReviews": False, "requiredApprovingReviewCount": 0,
             "requiresCodeOwnerReviews": True, "requireLastPushApproval": True,
             "matchingRefs": {"pageInfo": {"hasNextPage": False}, "nodes": [{"name": "main"}]}},
        ]}
        matched = matching_classic_rules(conn, "main")
        self.assertEqual(len(matched), 1)
        self.assertTrue(classic_blocks_direct_push(matched[0]))
        self.assertEqual(approval_requirements([PULL], matched), (True, True))
        self.assertEqual(approval_requirements([PULL], []), (False, False))
        codeowner_pull = {"type": "pull_request", "parameters": {"require_code_owner_review": True}}
        self.assertEqual(approval_requirements([codeowner_pull], []), (True, False))

    def rejects_truncated_classic_protection_readback(self):
        with self.assertRaises(ValueError):
            matching_classic_rules({"pageInfo": {"hasNextPage": True}, "nodes": []})
        with self.assertRaises(ValueError):
            matching_classic_rules({"pageInfo": {"hasNextPage": False}, "nodes": [
                {"pattern": "main", "matchingRefs": {"pageInfo": {"hasNextPage": True}, "nodes": []}}]})


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(FactoryProtectionTests(name) for name in dir(FactoryProtectionTests)
                              if name.startswith(("accepts_", "rejects_")))
