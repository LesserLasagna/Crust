"""Readiness and delivery share one effective branch-protection policy."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from factorylib.protection import (approval_requirements, classic_blocks_beyond_push_allowlist,  # noqa: E402
                                   classic_blocks_direct_push, classic_protection_selection,
                                   main_classic_rules, required_checks, validated_connection)

PULL = {"type": "pull_request", "parameters": {"required_review_thread_resolution": True,
                                               "allowed_merge_methods": ["merge"]}}
FRESH = {"type": "required_status_checks", "parameters": {
    "strict_required_status_checks_policy": True, "required_status_checks": []}}
GATE = {"type": "required_status_checks", "parameters": {
    "strict_required_status_checks_policy": False, "required_status_checks": [{"context": "gate"}]}}


class FactoryProtectionTests(unittest.TestCase):
    def accepts_freshness_and_gate_split_across_rules_without_requiring_squash(self):
        self.assertEqual(required_checks([PULL, FRESH, GATE]), [{"context": "gate"}])

    def rejects_missing_freshness_gate_or_thread_resolution(self):
        unresolved = {"type": "pull_request", "parameters": {"allowed_merge_methods": ["merge"]}}
        for rules in ([PULL, GATE], [PULL, FRESH], [FRESH, GATE], [unresolved, FRESH, GATE], {}):
            with self.subTest(rules=rules), self.assertRaises(ValueError):
                required_checks(rules)

    def rejects_required_merge_queue_for_immediate_atomic_delivery(self):
        queue = {"type": "merge_queue", "parameters": {}}
        with self.assertRaisesRegex(ValueError, "merge queue"):
            required_checks([PULL, FRESH, GATE, queue])

    def accepts_main_classic_rule_lookup_and_detects_approval_and_lock_requirements(self):
        self.assertEqual(main_classic_rules({"name": "main", "branchProtectionRule": None}), [])
        matched = main_classic_rules({
            "name": "main",
            "branchProtectionRule": {
                "pattern": "main", "requiresApprovingReviews": False, "requiredApprovingReviewCount": 0,
                "requiresCodeOwnerReviews": True, "requireLastPushApproval": True,
            },
        })
        self.assertEqual(len(matched), 1)
        self.assertTrue(classic_blocks_direct_push(matched[0]))
        self.assertTrue(classic_blocks_direct_push({"lockBranch": True}))
        self.assertTrue(classic_blocks_beyond_push_allowlist({"lockBranch": True}))
        self.assertTrue(classic_blocks_direct_push({"restrictsPushes": True}))
        self.assertFalse(classic_blocks_beyond_push_allowlist({"restrictsPushes": True}))
        self.assertEqual(approval_requirements([PULL], matched), (True, True, 1))
        self.assertEqual(approval_requirements([PULL], []), (False, False, 0))
        codeowner_pull = {"type": "pull_request", "parameters": {"require_code_owner_review": True}}
        self.assertEqual(approval_requirements([codeowner_pull], []), (True, False, 1))
        two_approvals = {"type": "pull_request", "parameters": {"required_approving_review_count": 2}}
        self.assertEqual(approval_requirements([two_approvals], []), (True, False, 2))
        self.assertIn('ref(qualifiedName:"refs/heads/main")', classic_protection_selection())
        self.assertIn("requiresCommitSignatures", classic_protection_selection())
        self.assertIn("lockBranch", classic_protection_selection("lockBranch"))

    def rejects_malformed_main_classic_rule_or_graphql_connections(self):
        for bad_ref in (
            None,
            {},
            {"name": "release", "branchProtectionRule": None},
            {"name": "main"},
            {"name": "main", "branchProtectionRule": "bad"},
        ):
            with self.subTest(bad_ref=bad_ref), self.assertRaises(ValueError):
                main_classic_rules(bad_ref)
        for bad_conn in (
            None,
            {},
            {"pageInfo": {"hasNextPage": True}, "nodes": []},
            {"pageInfo": {"hasNextPage": None}, "nodes": []},
            {"pageInfo": {"hasNextPage": False}, "nodes": None},
            {"pageInfo": {"hasNextPage": False}, "nodes": [None]},
        ):
            with self.subTest(bad_conn=bad_conn), self.assertRaises(ValueError):
                validated_connection(bad_conn, "test")
        self.assertEqual(
            validated_connection({"pageInfo": {"hasNextPage": False}, "nodes": [{"id": 1}]}, "test"),
            [{"id": 1}],
        )


def load_tests(loader, tests, pattern):
    return unittest.TestSuite(FactoryProtectionTests(name) for name in dir(FactoryProtectionTests)
                              if name.startswith(("accepts_", "rejects_")))
