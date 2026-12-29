"""Protected two-PR delivery through the public controller entry point."""

import base64
import contextlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import time
import unittest
from unittest.mock import patch

from test_factory_controller import FactoryControllerTests
from test_factory_worker import ROOT

sys.path.insert(0, str(ROOT / "scripts"))
from factorylib import quality as quality_module
from factorylib.delivery import Delivery, finalized, verify_done  # noqa: E402
from factorylib.forge import (  # noqa: E402
    ReviewEvidenceMissing,
    ReviewEvidencePending,
    completed_review_details,
)
from factorylib.process import BudgetExhausted, Cancelled  # noqa: E402


class FactoryDeliveryTests(FactoryControllerTests):
    def controller(self, timeout=60):
        for _ in range(3):
            result = super().controller(timeout=timeout)
            if (not (self.directory / "externally-merge-at-final-read").exists()
                    or result.returncode == 0 or "state changed before merge" not in result.stderr):
                return result
        return result

    def external_wait(self, seconds):
        policy = self.tree / "factory/runtime-policy.json"
        settings = json.loads(policy.read_text())
        settings["external_wait_seconds"] = seconds
        policy.write_text(json.dumps(settings))

    def setUp(self):
        super().setUp()
        # Verification that succeeds must never race this budget on a slow runner. Only a test
        # whose evidence stays pending, and which accepts either exhaustion path, may use 1 s.
        self.external_wait(30)
        work = self.tree / "factory/work-items/WI-1001-issue-1001.md"
        work.parent.mkdir(parents=True, exist_ok=True)
        # The score-to-handoff correction gives the delivery branch a real commit beyond main.
        work.write_text("- **Status**: `score`\n- **GitHub Issue**: `#1001`\n"
                        "- **Target Branch**: `feat/issue-1001-issue-1001`\n")
        archive = self.tree / "openspec/changes/archive/2026-12-16-issue-1001"
        archive.mkdir(parents=True)
        (archive / "proposal.md").write_text("Archived fixture.\n")
        (self.tree / "openspec/specs/core").mkdir(parents=True)
        (self.tree / "openspec/specs/core/spec.md").write_text("Living specification fixture.\n")
        review = self.tree / ".github/workflows/droid-review.yml"
        review.parent.mkdir(parents=True)
        shutil.copy(ROOT / ".github/workflows/droid-review.yml", review)
        hooks = self.tree / "scripts/install-hooks"
        hooks.parent.mkdir(exist_ok=True)
        hooks.write_text("#!/bin/sh\nexit 0\n")
        hooks.chmod(0o755)
        subprocess.run(["git", "-C", str(self.tree), "add", "."], check=True)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"], text=True).strip()
        body = (f"tree {tree}\nparent {self.head}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                "committer Fixture <fixture@example.test> 0 +0000\n\nhandoff fixture\n")
        self.head = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            input=body, text=True).strip()
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "refs/heads/main", self.head], check=True)
        self.remote = self.directory / "remote.git"
        subprocess.run(["git", "clone", "-q", "--bare", str(self.tree), str(self.remote)], check=True)
        (self.directory / "forge-state.json").write_text(json.dumps({
            "labels": [{"name": "feature-pipeline"}, {"name": "stage:handoff"},
                      {"name": "type: feature"}, {"name": "area: core"}, {"name": "P2"}],
            "comments": [], "items": [], "prs": [], "closed": False}))
        clauses = """
elif args[:2] == ['pr','list']:
    branch = args[args.index('--head')+1]
    base_filter = args[args.index('--base')+1] if '--base' in args else None
    value = [pr for pr in state['prs'] if pr['headRefName'] == branch and (base_filter is None or pr.get('baseRefName') == base_filter)]
    if (root/'fork-pr').exists():
        value = value + [{'number':99, 'headRefName':branch, 'headRefOid':'c'*40, 'baseRefName':'main',
                          'isDraft':False, 'state':'OPEN', 'mergedAt':None, 'mergeCommit':None,
                          'body':'<!-- crust-factory-delivery:v1 issue=1001 kind=implementation -->',
                          'title':'fork', 'url':'', 'isCrossRepository':True}]
elif args[:2] == ['pr','create']:
    branch = args[args.index('--head')+1]
    head = subprocess.check_output(['git','--git-dir',str(root/'remote.git'),
                                    'rev-parse',branch], text=True).strip()
    pr = {'number':len(state['prs'])+80, 'headRefName':branch, 'headRefOid':head,
          'baseRefName':'main','isDraft':False,'state':'OPEN','mergedAt':None,
          'mergeCommit':None,'body':args[args.index('--body')+1],'isCrossRepository':False,
          'title':args[args.index('--title')+1],
          'url':'https://github.com/LesserLasagna/Crust/pull/80'}
    state['prs'].append(pr)
    value = pr
elif args[:2] == ['pr','view']:
    pr = next(pr for pr in state['prs'] if pr['number'] == int(args[2]))
    final_read = 'closingIssuesReferences' in args[args.index('--json')+1]
    if (root/'retarget-at-final-read').exists() and final_read:
        pr['baseRefName'] = 'release'
    if final_read and (root/'externally-merge-at-final-read').exists() and pr['state'] == 'OPEN':
        # A separately authorized merge lands between evidence and the final readback.
        subprocess.run(['git','--git-dir',str(root/'remote.git'),'update-ref',
                        'refs/heads/main',pr['headRefOid']],check=True)
        if (root/'delete-merged-branch').exists():
            subprocess.run(['git','--git-dir',str(root/'remote.git'),'update-ref','-d',
                            'refs/heads/'+pr['headRefName']],check=True)
        pr.update(state='MERGED',mergedAt='2026-12-17T00:00:00Z',mergeCommit={'oid':pr['headRefOid']})
        with (root/'forge-calls.jsonl').open('a') as stream:
            stream.write(json.dumps(['pr','merge',str(pr['number']),'--squash','--match-head-commit',
                                     pr['headRefOid'],'--subject',
                                     'Separately authorized fixture merge'])+'\\n')
    value = dict(pr)
    runs = state.setdefault('review_runs', {})
    run_key = f"{pr['number']}:{pr['headRefOid']}"
    if run_key not in runs:
        runs[run_key] = {'ref': value['baseRefName'], 'sha': value['baseRefOid']}
    if not final_read and (root/'release-during-wait').exists():
        value['baseRefName'] = 'release'
        runs[run_key]['ref'] = 'release'
    if (root/'changed-head').exists(): value['headRefOid'] = 'b'*40
    value['closingIssuesReferences'] = [{'number':1001}] if (root/'manual-link').exists() else []
    if (root/'approved-pr').exists():
        value['reviewDecision'] = 'APPROVED'
    elif (root/'require-human-approval').exists() or (root/'require-codeowner-approval').exists() or (root/'require-classic-approval').exists():
        value['reviewDecision'] = None if (root/'null-review-decision').exists() else 'REVIEW_REQUIRED'
    else:
        value['reviewDecision'] = None
    value['mergeStateStatus'] = 'BLOCKED' if (root/'merge-state-blocked').exists() else 'CLEAN'
    if pr['state'] == 'OPEN' and subprocess.run(
            ['git','--git-dir',str(root/'remote.git'),'merge-base','--is-ancestor',
             pr['headRefOid'],'main']).returncode == 0:
        (root/'merged-readback-polled').touch()
        if (root/'cancel-during-merged-readback').exists():
            os.kill(os.getppid(), signal.SIGTERM)
    if final_read and (root/'retarget-after-final-read').exists():
        # The race: the stored target flips only after the verified readback was served.
        pr['baseRefName'] = 'release'
elif args[:2] == ['pr','ready']:
    pr = next(pr for pr in state['prs'] if pr['number'] == int(args[2]))
    pr['isDraft'] = False
elif args[:2] == ['pr','merge']:
    pr = next(pr for pr in state['prs'] if pr['number'] == int(args[2]))
    if (root/'deny-merge').exists() or (root/'deny-metadata').exists() and pr['headRefName'].startswith('meta/'): sys.exit(1)
    expected = args[args.index('--match-head-commit')+1]
    if expected != pr['headRefOid']: sys.exit(1)
    base_before = subprocess.check_output(['git','--git-dir',str(root/'remote.git'),'rev-parse','main'],text=True).strip()
    subprocess.run(['git','--git-dir',str(root/'remote.git'),'update-ref',
                    'refs/heads/main',expected],check=True)
    if (root/'delete-merged-branch').exists():
        subprocess.run(['git','--git-dir',str(root/'remote.git'),'update-ref','-d',
                        'refs/heads/'+pr['headRefName']],check=True)
    pr.update(state='MERGED',mergedAt='2026-12-16T00:00:00Z',mergeCommit={'oid':expected},baseRefOid=base_before)
elif args[:2] == ['issue','close']:
    state['closed'] = True
elif args[:3] == ['auth','setup-git']:
    pass
elif args[0] == 'api' and '/rules/branches/main' in args[1]:
    if '--include' in args: print('HTTP/2.0 200 OK\\n')
    pr_params = {'required_review_thread_resolution':True, 'allowed_merge_methods':['squash']}
    if (root/'require-human-approval').exists(): pr_params['required_approving_review_count'] = 1
    if (root/'require-codeowner-approval').exists(): pr_params['require_code_owner_review'] = True
    if (root/'require-last-push-approval').exists(): pr_params['require_last_push_approval'] = True
    value = [
        {'type':'pull_request','ruleset_id':123,'parameters':pr_params},
        {'type':'required_status_checks','ruleset_id':123,'parameters':{
            'strict_required_status_checks_policy':True,
            'required_status_checks':[{'context':'gate'}]}}]
    if (root/'require-signatures').exists():
        value.append({'type':'required_signatures','ruleset_id':123})
elif args[0] == 'api' and '/commits/' in args[1] and '/check-runs' in args[1]:
    if (root/'cancel-wait').exists(): os.kill(os.getppid(), signal.SIGTERM)
    stall = (root/'stall-moved-main').exists()
    if (root/'move-main-always').exists() or ((root/'move-main').exists() or stall) and not (root/'main-moved').exists():
        remote = str(root/'remote.git')
        parent = subprocess.check_output(['git','--git-dir',remote,'rev-parse','main'],text=True).strip()
        tree = subprocess.check_output(['git','--git-dir',remote,'rev-parse','main^{tree}'],text=True).strip()
        count = int((root/'main-moved').read_text())+1 if (root/'main-moved').exists() else 1
        body = ('tree '+tree+'\\nparent '+parent+'\\nauthor Fixture <fixture@example.test> 0 +0000\\n'
                'committer Fixture <fixture@example.test> 0 +0000\\n\\nmove main '+str(count)+'\\n')
        head = subprocess.check_output(['git','--git-dir',remote,'hash-object','-t','commit','-w','--stdin'],
                                       input=body,text=True).strip()
        subprocess.run(['git','--git-dir',remote,'update-ref','refs/heads/main',head],check=True)
        (root/'main-moved').write_text(str(count))
    sha = args[1].split('/commits/')[1].split('/')[0]
    # Main movement alone does not trigger a fresh review of an unchanged PR head.
    pending = stall and subprocess.run(['git','--git-dir',str(root/'remote.git'),'merge-base',
                                        '--is-ancestor','main',sha]).returncode != 0
    value = {'check_runs':[{'name':'gate','status':'in_progress' if pending else 'completed','conclusion':
        'skipped' if (root/'skipped-ci').exists() else 'success',
        'head_sha':sha, 'app':{'slug':'github-actions'}},
        {'name':'test-pipeline','status':'completed','conclusion':
         'failure' if (root/'failing-pipeline-tests').exists() else 'success',
         'head_sha':sha, 'app':{'slug':'github-actions'}}]}
elif args[0] == 'api' and '/commits/' in args[1] and '/status' in args[1]:
    value = {'statuses':[]}
elif args[:2] == ['api','graphql']:
    query = next((arg for arg in args if arg.startswith('query=')), '')
    if 'projectV2(number' in query:
        workflows = [{'name':name, 'enabled':True} for name in (
            'Auto-add to project', 'Item added to project', 'Item closed', 'Pull request merged')]
        if (root/'fail-audit-project').exists():
            workflows = [dict(workflow, enabled=False) if workflow['name'] == 'Item closed' else workflow
                         for workflow in workflows]
        value = {'data':{'user':{'projectV2':{'workflows':{'nodes':workflows}}}}}
    elif 'nodes(ids:$ids)' in query:
        req_ids = [arg.split('=',1)[1] for arg in args if arg.startswith('ids[]=')]
        by_id = {}
        for pr_threads in state.setdefault('pr_threads', {}).values():
            for th in pr_threads:
                if th.get('id'):
                    by_id[th['id']] = th
        state['thread_detail_fetches'] = state.get('thread_detail_fetches', 0) + 1
        if (root/'human-reply-on-recheck').exists() and state['thread_detail_fetches'] >= 2:
            for th in by_id.values():
                if not th.get('isResolved'):
                    nodes = th['comments']['nodes']
                    if not any(n.get('author',{}).get('__typename') == 'User' for n in nodes):
                        nodes.append({'author':{'__typename':'User','login':'maintainer'},'body':'Late human objection.'})
        if (root/'resolve-with-human-during-detail').exists():
            resolved_nodes = []
            for tid in req_ids:
                th = by_id.get(tid)
                if th is None:
                    resolved_nodes.append(None)
                    continue
                detail_copy = json.loads(json.dumps(th))
                detail_copy['isResolved'] = True
                detail_copy['resolvedBy'] = (
                    {'__typename': 'User', 'login': 'maintainer'}
                    if (root/'resolved-by-human-during-detail').exists() else None
                )
                detail_copy['comments']['nodes'].append({
                    'author': {'__typename': 'User', 'login': 'maintainer'},
                    'body': 'Resolved mid-read with human reply.',
                })
                resolved_nodes.append(detail_copy)
            value = {'data': {'nodes': resolved_nodes}}
        else:
            value = {'data':{'nodes':[by_id.get(tid) for tid in req_ids]}}
    elif 'addPullRequestReviewThreadReply' in query:
        tid = next(arg.split('=',1)[1] for arg in args if arg.startswith('threadId='))
        reply_body = next(arg.split('=',1)[1] for arg in args if arg.startswith('body='))
        state.setdefault('thread_mutations', []).append(['reply', tid])
        state.setdefault('thread_replies', []).append({'threadId':tid, 'body':reply_body})
        for pr_threads in state.setdefault('pr_threads', {}).values():
            for th in pr_threads:
                if th.get('id') == tid:
                    th['comments']['nodes'].append({'author':{'__typename':'User','login':'maintainer'},'body':reply_body})
        value = {'data':{'addPullRequestReviewThreadReply':{'comment':{'id':f'PRRC_{len(state["thread_replies"])}'}}}}
    elif 'resolveReviewThread' in query:
        tid = next(arg.split('=',1)[1] for arg in args if arg.startswith('threadId='))
        if (root/'fail-resolve-thread-once').exists():
            (root/'fail-resolve-thread-once').unlink()
            sys.exit(1)
        state.setdefault('thread_mutations', []).append(['resolve', tid])
        state.setdefault('resolved_threads', []).append(tid)
        for pr_threads in state.setdefault('pr_threads', {}).values():
            for th in pr_threads:
                if th.get('id') == tid:
                    th['isResolved'] = True
        value = {'data':{'resolveReviewThread':{'thread':{'id':tid, 'isResolved':True}}}}
    else:
        num_arg = next((arg.split('=',1)[1] for arg in args if arg.startswith('number=')), None)
        pr = next((item for item in state['prs'] if num_arg and item['number'] == int(num_arg)),
                  state['prs'][-1] if state['prs'] else {'number': 0, 'headRefOid': '', 'headRefName': ''})
        decision = None
        if (root/'changes-requested').exists():
            decision = 'CHANGES_REQUESTED'
        elif (root/'approved-pr').exists():
            decision = 'APPROVED'
        elif (root/'require-human-approval').exists() or (root/'require-codeowner-approval').exists() or (root/'require-classic-approval').exists():
            decision = None if (root/'null-review-decision').exists() else 'REVIEW_REQUIRED'
        reviews = []
        if (root/'approved-last-push').exists():
            reviews = [{'state':'APPROVED','commit':{'oid':pr['headRefOid']}}]
        elif (root/'approved-pr').exists():
            reviews = [{'state':'APPROVED','commit':{'oid':'0'*40}}]
        classic_rule = None
        if (root/'require-classic-approval').exists():
            classic_rule = {'pattern':'main','requiresApprovingReviews':True,
                            'requiredApprovingReviewCount':1,'requiresCodeOwnerReviews':False,
                            'requireLastPushApproval':False,'requiresCommitSignatures':False}
        if (root/'require-classic-signatures').exists():
            classic_rule = {'pattern':'main','requiresApprovingReviews':False,
                            'requiredApprovingReviewCount':0,'requiresCodeOwnerReviews':False,
                            'requireLastPushApproval':False,'requiresCommitSignatures':True}
        pr_key = str(pr.get('number', 0))
        pr_threads = state.setdefault('pr_threads', {}).setdefault(pr_key, [])
        readme_text = ''
        if pr.get('headRefOid'):
            show = subprocess.run(['git','--git-dir',str(root/'remote.git'),'show',pr['headRefOid']+':README.md'],
                                  capture_output=True, text=True)
            readme_text = show.stdout if show.returncode == 0 else ''
        fix_count = readme_text.count('Droid review fixed.')
        is_meta = pr.get('headRefName', '').startswith('meta/')
        if (root/'bot-review-large-resolved-history').exists() and not is_meta and not pr_threads:
            huge_body = 'x' * 30000
            for idx in range(50):
                pr_threads.append({
                    'id': f'PRRT_hist_{pr_key}_{idx}',
                    'isResolved': True,
                    'resolvedBy': {'__typename':'User','login':'maintainer'},
                    'path': 'README.md',
                    'line': 1,
                    'comments': {'pageInfo':{'hasNextPage':False},'nodes':[
                        {'author':{'__typename':'User','login':'maintainer'},'body':huge_body}]},
                })
        if (root/'human-reply-after-first-revision').exists() and not is_meta and 'Revision implemented.' in readme_text:
            if not any(t.get('id') == f'PRRT_late_human_{pr_key}' for t in pr_threads):
                pr_threads.append({
                    'id': f'PRRT_late_human_{pr_key}',
                    'isResolved': False,
                    'comments': {'pageInfo':{'hasNextPage':False},'nodes':[
                        {'author':{'__typename':'User','login':'maintainer'},'body':'Stop and wait for human review.'}]},
                })
        if (root/'bot-review-thirteen-findings').exists() and not is_meta:
            if not pr_threads:
                for idx in range(1, 14):
                    fid = f'f-item-{idx}'
                    finding_json = json.dumps({'id':fid,'sev':'P2','cat':'correctness','head':pr['headRefOid'],'title':f'Finding {idx}'})
                    pr_threads.append({
                        'id': f'PRRT_13_{pr_key}_{idx}',
                        'isResolved': False,
                        'finding_id': fid,
                        'finding_head': pr['headRefOid'],
                        'comments': {'pageInfo':{'hasNextPage':False},'nodes':[
                            {'author':{'__typename':'Bot','login':'github-actions'},
                             'body':f'Finding {idx}.\\n<!-- droid-finding:v1 '+finding_json+' -->\\n<!-- factory-pr-inline-comment: run-type=droid-review -->'}]},
                    })
            for th in pr_threads:
                fid = th.get('finding_id', '')
                if fix_count >= 2 or (fix_count == 1 and fid not in ('f-item-1', 'f-item-13')):
                    th['isResolved'] = True
                    th['resolvedBy'] = None
        needs_bot_thread = (
            ((root/'bot-review-until-fixed').exists() and not is_meta and fix_count == 0)
            or ((root/'bot-review-always-open').exists() and not is_meta)
            or ((root/'bot-review-with-human-reply').exists() and not is_meta and fix_count == 0)
            or ((root/'bot-review-mixed-dismissed').exists() and not is_meta and fix_count == 0)
            or ((root/'bot-review-mixed-unknown').exists() and not is_meta and fix_count == 0)
            or ((root/'bot-review-on-metadata').exists() and is_meta)
        )
        if needs_bot_thread and not any(t.get('finding_head') == pr['headRefOid'] for t in pr_threads):
            finding_json = json.dumps({'id':'f-doc-fix','sev':'P2','cat':'correctness','head':pr['headRefOid'],'title':'Fix README wording'})
            th_comments = [{'author':{'__typename':'Bot','login':'github-actions'},
                            'body':'Fix README wording.\\n<!-- droid-finding:v1 '+finding_json+' -->\\n<!-- factory-pr-inline-comment: run-type=droid-review -->'}]
            if (root/'bot-review-with-human-reply').exists():
                th_comments.append({'author':{'__typename':'User','login':'maintainer'},'body':'Wait for human sign-off.'})
            pr_threads.append({
                'id': f'PRRT_bot_{pr_key}_{len(pr_threads)+1}',
                'isResolved': False,
                'finding_id': 'f-doc-fix',
                'finding_head': pr['headRefOid'],
                'comments': {'pageInfo':{'hasNextPage':False},'nodes':th_comments},
            })
            if (root/'bot-review-mixed-dismissed').exists() or (root/'bot-review-mixed-unknown').exists():
                extra_json = json.dumps({'id':'f-other','sev':'P2','cat':'correctness','head':pr['headRefOid'],'title':'Extra thread'})
                pr_threads.append({
                    'id': f'PRRT_extra_{pr_key}',
                    'isResolved': False,
                    'finding_id': 'f-other',
                    'finding_head': pr['headRefOid'],
                    'comments': {'pageInfo':{'hasNextPage':False},'nodes':[
                        {'author':{'__typename':'Bot','login':'github-actions'},
                         'body':'Extra thread.\\n<!-- droid-finding:v1 '+extra_json+' -->\\n<!-- factory-pr-inline-comment: run-type=droid-review -->'}]},
                })
        if (root/'bot-review-until-fixed').exists() and not is_meta and fix_count >= 1:
            for th in pr_threads:
                if th.get('finding_id') == 'f-doc-fix':
                    th['isResolved'] = True
                    th['resolvedBy'] = None
        if (root/'skip-review-for-draft-head').exists() and not is_meta and not pr.get('isDraft'):
            reviewed_head = (root/'skip-review-for-draft-head').read_text().strip()
            if pr.get('headRefOid') != reviewed_head:
                for th in pr_threads:
                    if th.get('finding_id') == 'f-doc-fix':
                        th['isResolved'] = True
                        th['resolvedBy'] = None
        if (((root/'bot-review-stale-after-clean').exists()
             or (root/'bot-review-stale-dismissed').exists()
             or (root/'bot-review-stale-unverified').exists())
                and not is_meta and not pr_threads):
            stale_head = 'a' * 40
            finding_json = json.dumps({'id':'f-stale','sev':'P2','cat':'correctness','head':stale_head,'title':'Old stale finding'})
            pr_threads.append({
                'id': f'PRRT_stale_{pr_key}',
                'isResolved': False,
                'path': 'README.md',
                'line': 1,
                'finding_head': stale_head,
                'comments': {'pageInfo':{'hasNextPage':False},'nodes':[
                    {'author':{'__typename':'Bot','login':'github-actions'},
                     'body':'Stale finding.\\n<!-- droid-finding:v1 '+finding_json+' -->\\n<!-- factory-pr-inline-comment: run-type=droid-review -->'}]},
            })
        if (root/'unresolved-thread').exists():
            threads_out = [{'isResolved':False}]
        elif 'comments(first:' in query and 'body' in query:
            threads_out = pr_threads
        elif 'comments(first:' in query:
            threads_out = [
                {
                    'id': t.get('id'),
                    'isResolved': t.get('isResolved', False),
                    'resolvedBy': t.get('resolvedBy'),
                    'comments': {
                        'pageInfo': (t.get('comments') or {}).get('pageInfo', {'hasNextPage': False}),
                        'nodes': [{'author': c.get('author')} for c in (t.get('comments') or {}).get('nodes', [])],
                    },
                }
                for t in pr_threads
            ]
        else:
            threads_out = [{'id':t.get('id'), 'isResolved':t.get('isResolved', False)} for t in pr_threads]
        has_unresolved = (
            False if (root/'resolved-by-human-during-detail').exists()
            else any(t.get('isResolved') is not True for t in threads_out)
        )
        merge_status = 'BLOCKED' if ((root/'merge-state-blocked').exists() or has_unresolved) else 'CLEAN'
        value = {'data':{'repository':{
            'pullRequest':{
                'reviewDecision':decision,
                'mergeStateStatus':merge_status,
                'reviewThreads':{'pageInfo':{'hasNextPage':False},'nodes':threads_out},
                'latestOpinionatedReviews':{'pageInfo':{'hasNextPage':False},'nodes':reviews}},
            'ref':{'name':'main','branchProtectionRule':classic_rule}}}}
elif args[0] == 'api' and '/actions/workflows/droid-review.yml/runs?' in args[1]:
    value = {'total_count':0,'workflow_runs':state.get('workflow_runs', [])}
elif args[0] == 'api' and '/jobs?' in args[1]:
    value = {'jobs':[{'status':'completed','conclusion':'success','steps':[
        {'name':name,'status':'completed','conclusion':
            'skipped' if (root/'skipped-review').exists() else 'success'}
        for name in ('Run Droid Auto Review','Verify the pinned review environment')]}]}
elif args[0] == 'api' and '/actions/runs/' in args[1]:
    if (root/'fail-actions-run-lookup').exists():
        sys.exit(1)
    if (root/'fail-actions-run-after-head').exists():
        prior_h = (root/'fail-actions-run-after-head').read_text().strip()
        if state.get('review_head') != prior_h:
            sys.exit(1)
    value = {'status':'completed','conclusion':'success','event':'pull_request',
             'head_sha':'b'*40 if (root/'stale-review').exists() else state['review_head'],
             'path':'.github/workflows/droid-review.yml',
             'run_attempt':1,'pull_requests':[{'number':state['review_pr'],
                 'base':state['review_runs'][f"{state['review_pr']}:{state['review_head']}"]}]}
elif args[0] == 'api' and '/compare/' in args[1]:
    value = {'status':'ahead'}
elif args[0] == 'api' and '/branches/main' in args[1]:
    value = {'commit':{'sha':subprocess.check_output(
        ['git','--git-dir',str(root/'remote.git'),'rev-parse','main'],text=True).strip()}}
elif args[0] == 'api' and '/contents/' in args[1]:
    import base64
    file = args[1].split('/contents/')[1].split('?')[0]
    ref = args[1].split('?ref=')[1] if '?ref=' in args[1] else 'main'
    content = subprocess.check_output(['git','--git-dir',str(root/'remote.git'),'show',ref+':'+file])
    if ref != 'main' and (root/'forged-workflow').exists(): content += b'# edited by the candidate\\n'
    value = {'encoding':'base64','content':base64.b64encode(content).decode()}
else:
    sys.exit(1)
"""
        source = self.forge.read_text().replace(
            "elif args[:2] == ['pr','list']:\n"
            "    value = state.get('prs', [])\n"
            "    if '--head' in args:\n"
            "        h = args[args.index('--head')+1]\n"
            "        value = [p for p in value if p.get('headRefName') == h]\n"
            "    if '--base' in args:\n"
            "        b = args[args.index('--base')+1]\n"
            "        value = [p for p in value if p.get('baseRefName') == b]\n",
            "",
        ).replace("else:\n    sys.exit(1)\n", clauses)
        source = source.replace(
            "    state['comments'][0]['body'] = body\n",
            """    state['comments'][0]['body'] = body
    if '\"revision\": 1' in body and state.get('prs'):
        if (root/'veto-changes-on-checkpoint').exists():
            (root/'changes-requested').touch()
        if (root/'veto-human-thread-on-checkpoint').exists():
            pr_key = str(state['prs'][0]['number'])
            th_list = state.setdefault('pr_threads', {}).setdefault(pr_key, [])
            if not any(t.get('id') == f'PRRT_checkpoint_veto_{pr_key}' for t in th_list):
                th_list.append({
                    'id': f'PRRT_checkpoint_veto_{pr_key}',
                    'isResolved': False,
                    'comments': {'pageInfo':{'hasNextPage':False},'nodes':[
                        {'author':{'__typename':'User','login':'maintainer'},'body':'Stop before launch.'}]},
                })
        if (root/'external-advance-on-checkpoint').exists():
            branch_name = state['prs'][0]['headRefName']
            parent_sha = subprocess.check_output(
                ['git','--git-dir',str(root/'remote.git'),'rev-parse',branch_name], text=True, timeout=30).strip()
            tree_sha = subprocess.check_output(
                ['git','--git-dir',str(root/'remote.git'),'rev-parse',parent_sha+'^{tree}'], text=True, timeout=30).strip()
            commit_body = chr(10).join([
                'tree ' + tree_sha,
                'parent ' + parent_sha,
                'author Maintainer <maintainer@example.test> 0 +0000',
                'committer Maintainer <maintainer@example.test> 0 +0000',
                '',
                'external branch advance',
                '',
            ])
            ext_sha = subprocess.check_output(
                ['git','--git-dir',str(root/'remote.git'),'hash-object','-t','commit','-w','--stdin'],
                input=commit_body, text=True, timeout=30).strip()
            subprocess.run(
                ['git','--git-dir',str(root/'remote.git'),'update-ref','refs/heads/'+branch_name,ext_sha],
                check=True, timeout=30)
            (root/'external-advance-on-checkpoint').unlink()
""",
        )
        source = source.replace("value = {}\n", """value = {}
for pr in state['prs']:
    if pr['state'] == 'OPEN':
        pr['headRefOid'] = subprocess.check_output(['git','--git-dir',str(root/'remote.git'),
                                                   'rev-parse',pr['headRefName']],text=True).strip()
        # GitHub marks a PR merged once its head reaches the base branch.
        if (not (root/'hold-merged-readback').exists() and pr['baseRefName'] == 'main'
                and subprocess.run(
                    ['git','--git-dir',str(root/'remote.git'),'merge-base','--is-ancestor',
                     pr['headRefOid'],'main']).returncode == 0):
            pr.update(state='MERGED', mergedAt='2026-12-17T00:00:00Z',
                      mergeCommit={'oid': subprocess.check_output(
                          ['git','--git-dir',str(root/'remote.git'),'rev-parse','main'],
                          text=True).strip()})
        else:
            pr['baseRefOid'] = subprocess.check_output(['git','--git-dir',str(root/'remote.git'),
                                                       'rev-parse','main'],text=True).strip()
""")
        source = source.replace(
            "value = state['comments']",
            """if '/issues/1001/' in args[1]:
        value = state['comments']
    else:
        pr = next(pr for pr in state['prs'] if pr['number'] == int(args[1].split('/issues/')[1].split('/')[0]))
        head = pr['headRefOid']
        state['review_head'] = head
        state['review_pr'] = pr['number']
        base_oid = subprocess.check_output(['git','--git-dir',str(root/'remote.git'),
                                            'rev-parse','main'],text=True).strip()
        reviewed_base = state.get('review_runs', {}).get(f"{pr['number']}:{head}", {}).get('sha') or base_oid
        summary = {'head':head,'securityReviewedHead':head,'securityReviewedBase':reviewed_base,'findings':[
            {'id':'resolved-1','sev':'P1','state':'resolved'},
            {'id':'dismissed-1','sev':'P2','state':'dismissed',
             'finding':{'id':'dismissed-1','severity':'P2','state':'dismissed'}}]}
        readme_show = subprocess.run(['git','--git-dir',str(root/'remote.git'),'show',head+':README.md'],
                                     capture_output=True, text=True)
        readme_body = readme_show.stdout if readme_show.returncode == 0 else ''
        fix_count = readme_body.count('Droid review fixed.')
        is_meta_pr = pr.get('headRefName', '').startswith('meta/')
        if (root/'bot-review-thirteen-findings').exists() and not is_meta_pr:
            # First revision leaves f-item-1 unchanged and omits f-item-13 (beyond the 12-item cap);
            # second revision resolves all 13.
            for idx in range(1, 14):
                fid = f'f-item-{idx}'
                still_open = (fix_count == 0) or (fix_count == 1 and idx in (1, 13))
                st_val = 'open' if still_open else 'resolved'
                summary['findings'].append({
                    'id':fid,'sev':'P2','state':st_val,
                    'finding':{'id':fid,'title':f'Finding {idx}','severity':'P2',
                               'path':'README.md','line':1,'body':f'Fix item {idx}.','state':st_val}
                })
        if (((root/'bot-review-until-fixed').exists() and not is_meta_pr)
                or ((root/'bot-review-always-open').exists() and not is_meta_pr)
                or ((root/'bot-review-with-human-reply').exists() and not is_meta_pr)
                or ((root/'bot-review-mixed-dismissed').exists() and not is_meta_pr)
                or ((root/'bot-review-mixed-unknown').exists() and not is_meta_pr)
                or ((root/'bot-review-on-metadata').exists() and is_meta_pr)):
            still_open = ((root/'bot-review-always-open').exists()
                          or (root/'bot-review-on-metadata').exists()
                          or fix_count == 0)
            st_val = 'open' if still_open else 'resolved'
            summary['findings'].append({
                'id':'f-doc-fix','sev':'P2','state':st_val,
                'finding':{'id':'f-doc-fix','title':'Fix README wording','severity':'P2',
                           'path':'README.md','line':1,'body':'Clarify README documentation wording.','state':st_val}
            })
        skip_draft_review = False
        if (root/'skip-review-for-draft-head').exists() and not is_meta_pr:
            reviewed_head = (root/'skip-review-for-draft-head').read_text().strip()
            if pr.get('isDraft') and head != reviewed_head:
                skip_draft_review = True
            else:
                st_val = 'open' if head == reviewed_head else 'resolved'
                summary['findings'].append({
                    'id':'f-doc-fix','sev':'P2','state':st_val,
                    'finding':{'id':'f-doc-fix','title':'Fix README wording','severity':'P2',
                               'path':'README.md','line':1,'body':'Clarify README documentation wording.','state':st_val}
                })
        if (root/'dismiss-after-checkpoint-push').exists() and not is_meta_pr:
            prior_head = (root/'dismiss-after-checkpoint-push').read_text().strip()
            st_val = 'open' if head == prior_head else 'dismissed'
            summary['findings'].append({
                'id':'f-doc-fix','sev':'P2','state':st_val,
                'finding':{'id':'f-doc-fix','title':'Fix README wording','severity':'P2',
                           'path':'README.md','line':1,'body':'Clarify README documentation wording.','state':st_val}
            })
        if (root/'omit-review-after-head').exists() and not is_meta_pr:
            prior_head = (root/'omit-review-after-head').read_text().strip()
            if head != prior_head:
                skip_draft_review = True
            else:
                summary['findings'].append({
                    'id':'f-doc-fix','sev':'P2','state':'open',
                    'finding':{'id':'f-doc-fix','title':'Fix README wording','severity':'P2',
                               'path':'README.md','line':1,'body':'Clarify README documentation wording.','state':'open'}
                })
        if (root/'bot-review-stale-after-clean').exists() and not is_meta_pr:
            summary['findings'].append({
                'id':'f-stale','sev':'P2','state':'resolved',
                'finding':{'id':'f-stale','title':'Old stale finding','severity':'P2',
                           'path':'README.md','line':1,'body':'Fixed.','state':'resolved'}
            })
        if (root/'bot-review-stale-dismissed').exists() and not is_meta_pr:
            summary['findings'].append({
                'id':'f-stale','sev':'P2','state':'dismissed',
                'finding':{'id':'f-stale','title':'Old stale finding','severity':'P2',
                           'path':'README.md','line':1,'body':'Dismissed.','state':'dismissed'}
            })
        if (root/'bot-review-mixed-dismissed').exists() and not is_meta_pr:
            summary['findings'].append({
                'id':'f-other','sev':'P2','state':'dismissed',
                'finding':{'id':'f-other','title':'Extra thread','severity':'P2',
                           'path':'README.md','line':1,'body':'Dismissed.','state':'dismissed'}
            })
        if (root/'open-review-finding').exists(): summary['findings'][0]['state'] = 'open'
        if (root/'nested-open-review-finding').exists(): summary['findings'][1]['finding']['state'] = 'open'
        if (root/'mismatched-nested-severity').exists(): summary['findings'][1]['finding']['severity'] = 'P1'
        if (root/'conflicting-nested-severity-alias').exists(): summary['findings'][1]['finding']['sev'] = 'P1'
        if (root/'malformed-review-finding').exists(): summary['findings'][0].pop('state')
        if (root/'missing-security-head').exists(): summary.pop('securityReviewedHead')
        if (root/'missing-security-base').exists(): summary.pop('securityReviewedBase')
        if (root/'mismatched-security-base').exists(): summary['securityReviewedBase'] = '0' * 40
        body = ('<!-- droid-review-summary:v1 -->\\n'
                '<!-- droid-review-state:v1 '+json.dumps(summary)+' -->\\n'
                'Code review: no findings.\\nSecurity review: no findings.\\n'
                '<!-- droid-review-completed:v1 head='+head+' run=7 attempt=1 -->')
        if (root/'missing-security').exists(): body = body.replace('Security review: no findings.','')
        if (root/'retargeted-review').exists(): state['review_runs'][f"{pr['number']}:{head}"]['ref'] = 'release'
        value = [] if skip_draft_review else [{'user':{'login':'untrusted' if (root/'forged-review').exists() else 'github-actions[bot]'},'body':body}]"""
        )
        self.forge.write_text(source)
        git = self.directory / "git"
        git.write_text(f"""#!/usr/bin/env python3
import json,os,pathlib,subprocess,sys
root=pathlib.Path(__file__).parent
args=sys.argv[1:]
with (root/'git-calls.jsonl').open('a') as stream: stream.write(json.dumps(args)+'\\n')
with (root/'git-secrets.jsonl').open('a') as stream:
    stream.write(json.dumps([args[0], sorted(set(os.environ) & {{'GH_TOKEN','GITHUB_TOKEN','FACTORY_API_KEY'}}),
                             os.environ.get('RDC_GATE_TARGET_VOLUME','')])+'\\n')
real={shutil.which('git')!r}
if args[0] == 'push' and (root/'deny-push').exists(): sys.exit(1)
if args[:3] == ['fetch','origin','main'] and (root/'move-main-before-atomic-fetch').exists():
    calls = (root/'forge-calls.jsonl').read_text() if (root/'forge-calls.jsonl').exists() else ''
    if 'closingIssuesReferences' in calls:
        parent = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),'rev-parse','main'],
                                         text=True, timeout=30).strip()
        mtree = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),
                                         'rev-parse','main^{{tree}}'],text=True, timeout=30).strip()
        body = ('tree '+mtree+'\\nparent '+parent+'\\nauthor Fixture <fixture@example.test> 0 +0000\\n'
                'committer Fixture <fixture@example.test> 0 +0000\\n\\nprep race main update\\n')
        moved = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),'hash-object',
                                         '-t','commit','-w','--stdin'],input=body,text=True,timeout=30).strip()
        subprocess.run([real,'--git-dir',str(root/'remote.git'),'update-ref','refs/heads/main',moved],
                       check=True, timeout=30)
        (root/'move-main-before-atomic-fetch').unlink()
if args[0] == 'push' and any(a.endswith(':refs/heads/main') for a in args):
    refspec = next(a for a in args if a.endswith(':refs/heads/main'))
    sha = refspec.split(':')[0]
    if (root/'server-stale-ref-push').exists():
        parent = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),'rev-parse','main'],
                                         text=True, timeout=30).strip()
        mtree = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),
                                         'rev-parse','main^{{tree}}'],text=True, timeout=30).strip()
        body = ('tree '+mtree+'\\nparent '+parent+'\\nauthor Fixture <fixture@example.test> 0 +0000\\n'
                'committer Fixture <fixture@example.test> 0 +0000\\n\\nserver race main update\\n')
        moved = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),'hash-object',
                                         '-t','commit','-w','--stdin'],input=body,text=True,timeout=30).strip()
        subprocess.run([real,'--git-dir',str(root/'remote.git'),'update-ref','refs/heads/main',moved],
                       check=True, timeout=30)
        (root/'server-stale-ref-push').unlink()
        print('! [remote rejected] main (cannot lock ref refs/heads/main: incorrect old value provided)',
              file=sys.stderr)
        sys.exit(1)
    if (root/'advance-main-to-branch-ancestor').exists():
        first_parent = subprocess.check_output([real,'rev-parse',sha+'^1'],text=True,timeout=30).strip()
        ancestor = subprocess.check_output([real,'rev-parse',sha+'^2~1'],text=True,timeout=30).strip()
        if ancestor == first_parent:
            sys.exit(2)
        subprocess.run([real,'--git-dir',str(root/'remote.git'),'update-ref','refs/heads/main',ancestor],
                       check=True, timeout=30)
        (root/'advanced-ancestor-main').write_text(ancestor)
        (root/'advance-main-to-branch-ancestor').unlink()
    if (root/'move-main-before-atomic-push').exists():
        parent = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),'rev-parse','main'],
                                         text=True, timeout=30).strip()
        mtree = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),
                                         'rev-parse','main^{{tree}}'],text=True, timeout=30).strip()
        body = ('tree '+mtree+'\\nparent '+parent+'\\nauthor Fixture <fixture@example.test> 0 +0000\\n'
                'committer Fixture <fixture@example.test> 0 +0000\\n\\nracing main update\\n')
        moved = subprocess.check_output([real,'--git-dir',str(root/'remote.git'),'hash-object',
                                         '-t','commit','-w','--stdin'],input=body,text=True,timeout=30).strip()
        subprocess.run([real,'--git-dir',str(root/'remote.git'),'update-ref','refs/heads/main',moved],
                       check=True, timeout=30)
        (root/'move-main-before-atomic-push').unlink()
    if (root/'deny-atomic-push').exists():
        sys.exit(1)
    if (root/'deny-metadata').exists():
        second = subprocess.run([real,'rev-parse',sha+'^2'],capture_output=True,text=True,timeout=30)
        meta = subprocess.run([real,'--git-dir',str(root/'remote.git'),'rev-parse',
                               'refs/heads/meta/issue-1001-issue-1001'],capture_output=True,text=True,timeout=30)
        if second.returncode == 0 and meta.returncode == 0 and second.stdout.strip() == meta.stdout.strip():
            sys.exit(1)
if args[:3] == ['remote','set-url','origin']:
    args[3]=str(root/'remote.git')
if args[-2:] in (['var','GIT_AUTHOR_IDENT'], ['var','GIT_COMMITTER_IDENT']):
    print('Fixture <fixture@example.test> 0 +0000')
    sys.exit(0)
if args[:2] == ['merge','--no-edit'] and (root/'real-merge').exists():
    os.execv(real,[real,'-c','user.name=Fixture','-c','user.email=fixture@example.test','-c','commit.gpgsign=false',*args,'--no-gpg-sign'])
if args[0] == 'commit' or args[:2] == ['merge','--no-edit']:
    tree=subprocess.check_output([real,'write-tree'],text=True).strip()
    parent=subprocess.check_output([real,'rev-parse','HEAD'],text=True).strip()
    body=('tree '+tree+'\\nparent '+parent+'\\nauthor Fixture <fixture@example.test> 0 +0000\\n'
          'committer Fixture <fixture@example.test> 0 +0000\\n\\nfixture commit\\n')
    if args[0] == 'merge':
        other=subprocess.check_output([real,'rev-parse',args[2]],text=True).strip()
        body=body.replace('\\nauthor ', '\\nparent '+other+'\\nauthor ',1)
    head=subprocess.check_output([real,'hash-object','-t','commit','-w','--stdin'],input=body,text=True).strip()
    subprocess.run([real,'update-ref','HEAD',head],check=True)
    sys.exit(0)
os.execv(real,[real,*args])
""")
        git.chmod(0o755)
        self.env["FACTORY_GIT_BIN"] = str(git)
        self.env["FACTORY_REMOTE_URL"] = str(self.remote)
        for name, body in (("gate", "printf 'gate: PASSED, every step ran\\n'"),
                           ("openspec", "exit 0")):
            path = self.directory / name
            path.write_text("#!/bin/sh\n" + body + "\n")
            path.chmod(0o755)
            self.env["FACTORY_GATE_CMD" if name == "gate" else "FACTORY_OPENSPEC_BIN"] = str(path)

    def recovers_two_separately_merged_prs_before_closing_the_issue(self):
        (self.directory / "externally-merge-at-final-read").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertIn({"name": "stage:done"}, state["labels"])
        for pr in state["prs"]:
            self.assertNotRegex(pr["body"].lower(), r"(closes|fixes|resolves)\s+#1001")
        calls = list(map(json.loads, (self.directory / "forge-calls.jsonl").read_text().splitlines()))
        merges = [call for call in calls if call[:2] == ["pr", "merge"]]
        self.assertEqual(len(merges), 2)
        for call in merges:
            self.assertIn("--squash", call)
            self.assertIn("--match-head-commit", call)
            self.assertNotIn("--admin", call)
            self.assertIn("Separately authorized fixture merge", call)
        git_calls = list(map(json.loads, (self.directory / "git-calls.jsonl").read_text().splitlines()))
        self.assertFalse(any("--force" in call or "--force-with-lease" in call for call in git_calls))
        self.assertFalse(any(call[0] == "push" and "HEAD:main" in call for call in git_calls))
        patches = [index for index, call in enumerate(calls)
                   if call[:3] == ["api", "--method", "PATCH"] and '"delivery_pr": 80' in call[-1]]
        self.assertTrue(patches)
        self.assertLess(patches[0], calls.index(merges[0]))
        secrets = list(map(json.loads, (self.directory / "git-secrets.jsonl").read_text().splitlines()))
        self.assertTrue(any(name == "push" for name, _, _ in secrets))
        self.assertEqual([entry for entry in secrets if entry[1]], [])
        self.assertTrue(all(volume.startswith("crust-factory-target-")
                            for name, _, volume in secrets if name in ("commit", "push")))
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual(len(state["prs"]), 2)
        self.assertEqual((self.tree / "README.md").read_text(), "Worker fixture.\n")

    def ignores_same_named_fork_prs_during_delivery(self):
        (self.directory / "fork-pr").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = list(map(json.loads, (self.directory / "forge-calls.jsonl").read_text().splitlines()))
        self.assertFalse(any("99" in call for call in calls if call[0] == "pr" and call[1] != "list"))

    def rejects_done_on_a_checkout_with_uncommitted_spec_edits(self):
        (self.tree / "openspec/specs/core/spec.md").write_text("Local edit.\n")
        result = subprocess.run(
            ["python3", "-B", str(ROOT / "scripts/factory-delivery"), "done", "--tree", str(self.tree),
             "--repo", "LesserLasagna/Crust", "--issue", "1001", "--slug", "issue-1001"],
            env=self.env, capture_output=True, text=True, timeout=30)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("clean checkout", result.stderr)

    def rejects_skipped_ci_missing_security_and_protection_failure(self):
        self.external_wait(1)
        for marker in ("skipped-ci", "missing-security", "missing-security-head",
                       "missing-security-base", "mismatched-security-base",
                       "open-review-finding", "nested-open-review-finding",
                       "mismatched-nested-severity", "conflicting-nested-severity-alias",
                       "malformed-review-finding",
                       "skipped-review", "changed-head", "unresolved-thread",
                       "stale-review", "forged-review", "forged-workflow",
                       "manual-link", "retargeted-review"):
            with self.subTest(marker=marker):
                flag = self.directory / marker
                flag.touch()
                result = self.controller()
                self.assertNotEqual(result.returncode, 0)
                state = json.loads((self.directory / "forge-state.json").read_text())
                self.assertFalse(state["closed"])
                self.assertNotIn({"name": "stage:done"}, state["labels"])
                self.assertTrue(all(pr["state"] == "OPEN" for pr in state["prs"]))
                self.assertEqual(len(state["prs"]), 1)
                flag.unlink()

    def cancels_during_external_wait_without_merge_or_completion(self):
        (self.directory / "cancel-wait").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cancelled", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["OPEN"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertIn("cancelled", report["checkpoint"]["blocker"])

    def revalidates_new_heads_after_normal_main_integration(self):
        (self.directory / "move-main").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertNotEqual(state["prs"][0]["headRefOid"], self.head)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        heads = {call["context"]["head"] for call in calls}
        integrated = state["prs"][0]["headRefOid"]
        before = subprocess.check_output(["git", "--git-dir", str(self.remote), "rev-parse",
                                          f"{integrated}^1"], text=True, timeout=30).strip()
        self.assertIn(before, heads)
        self.assertIn(integrated, heads)
        git_calls = list(map(json.loads, (self.directory / "git-calls.jsonl").read_text().splitlines()))
        self.assertIn(["merge", "--no-edit", "origin/main"], git_calls)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["main_refresh"], 1)

    def exhausts_main_refresh_budget_without_merging_or_closing(self):
        (self.directory / "move-main-always").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("main-refresh budget exhausted", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["OPEN"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["main_refresh"], 3)

    def exhausts_persisted_revision_budget_without_later_worker_launches(self):
        (self.directory / "mode").write_text("revision-loop")
        state = json.loads((self.directory / "forge-state.json").read_text())
        state["labels"] = [{"name":"feature-pipeline"}, {"name":"stage:score"}]
        (self.directory / "forge-state.json").write_text(json.dumps(state))
        intake = self.directory / "intake"
        intake.write_text("#!/bin/sh\nexit 0\n")
        intake.chmod(0o755)
        # Three full revision cycles run about 370 bounded commands; slower CI runners need more room.
        self.env["FACTORY_INTAKE_BIN"] = str(intake)
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("revision budget exhausted", result.stderr)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 3)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 3)
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("revision budget exhausted", result.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 3)

    def recovers_the_persisted_revision_reason(self):
        (self.directory / "mode").write_text("scorer-revise")
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [{"name": "feature-pipeline"}, {"name": "stage:score"}]
        state_path.write_text(json.dumps(state))
        intake = self.directory / "intake"
        intake.write_text("#!/bin/sh\nexit 0\n")
        intake.chmod(0o755)
        self.env["FACTORY_INTAKE_BIN"] = str(intake)
        reason = "Independent scorers require a bounded revision"
        for _ in range(2):
            result = self.controller(timeout=30)
            self.assertNotEqual(result.returncode, 0)
            report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
            self.assertEqual(report["checkpoint"]["stage"], "implement", result.stderr)
            self.assertEqual(report["checkpoint"]["reason"], reason)
            self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
            comments = json.loads(state_path.read_text())["comments"]
            self.assertTrue(any(f'"reason": "{reason}"' in comment["body"] for comment in comments))

    def mutation_failure(self, marker):
        (self.directory / marker).touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertNotIn({"name":"stage:done"}, state["labels"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertTrue(report["checkpoint"]["blocker"])
        (self.directory / marker).unlink()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual(len(state["prs"]), 2)
        self.assertTrue(state["closed"])

    def recovers_checkpoint_failure_without_duplicate_delivery(self):
        self.mutation_failure("fail-checkpoint")

    def recovers_comment_failure_without_duplicate_delivery(self):
        self.mutation_failure("fail-comment")

    def recovers_label_failure_without_duplicate_delivery(self):
        self.mutation_failure("fail-label")

    def recovers_push_failure_without_duplicate_delivery(self):
        self.mutation_failure("deny-push")

    def resumes_metadata_delivery_without_reimplementation_or_duplicate_prs(self):
        (self.directory / "deny-metadata").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "OPEN"])
        self.assertFalse(state["closed"])
        (self.directory / "deny-metadata").unlink()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertTrue(state["closed"])
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertTrue(all(call["context"]["stage"] == "score" for call in calls))


    def partial_transition(self, previous, current):
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"]
                           if not label["name"].startswith("stage:")]
        state["labels"].append({"name": f"stage:{current}"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": f"<!-- crust-factory-checkpoint:v1 issue=1001 stage={previous} "
                    "slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads(state_path.read_text())
        self.assertTrue(state["closed"])
        self.assertEqual(len(state["comments"]), 1)
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])

    def recovers_partial_score_transition_before_protected_delivery(self):
        self.partial_transition("implement", "score")

    def recovers_partial_handoff_transition_before_protected_delivery(self):
        self.partial_transition("score", "handoff")

    def finalizes_only_the_standalone_status_field_and_preserves_crlf(self):
        handoff = "- **Status**: `handoff`"
        done = "- **Status**: `done`"
        body = handoff + "\r\n- **Quoted example**: " + handoff + "\r\n"
        self.assertEqual(finalized(body), done + "\r\n- **Quoted example**: " + handoff + "\r\n")

    def translates_missing_identity_and_preserves_cancellation_in_identity_env(self):
        class FakeController:
            def __init__(self, handler):
                self.handler = handler
                self.calls = []
                self.state = {"work_item": "WI-1001", "slug": "issue-1001"}

            def git(self, *args):
                self.calls.append(args)
                return self.handler(*args)

        ok = FakeController(lambda *_: "Factory Bot <bot@example.test> 1700000000 +0000")
        self.assertEqual(
            Delivery(ok, 1001).identity_env("AUTHOR"),
            {"GIT_AUTHOR_NAME": "Factory Bot", "GIT_AUTHOR_EMAIL": "bot@example.test"},
        )
        self.assertEqual(ok.calls, [("-c", "user.useConfigOnly=true", "var", "GIT_AUTHOR_IDENT")])

        def raise_err(exc):
            def _run(*_):
                raise exc
            return _run

        with self.assertRaisesRegex(ValueError, "environment configuration failure"):
            Delivery(FakeController(raise_err(ValueError("remote command failed"))), 1001).identity_env("COMMITTER")
        with self.assertRaises(Cancelled):
            Delivery(FakeController(raise_err(Cancelled("stopped"))), 1001).identity_env("AUTHOR")
        with self.assertRaises(BudgetExhausted):
            Delivery(FakeController(raise_err(BudgetExhausted("timeout"))), 1001).identity_env("AUTHOR")

    def rejects_done_when_current_main_fails_strict_spec_validation(self):
        tree = Path(self.temp.name) / "terminal-tree"
        work = tree / "factory/work-items/WI-019-fresh-spec.md"
        work.parent.mkdir(parents=True)
        body = ("- **Status**: `done`\n- **GitHub Issue**: `#1001`\n"
                "- **Target Branch**: `feat/issue-1001-fresh-spec`\n")
        work.write_text(body)
        main = "c" * 40
        merges = {"implementation": "a" * 40, "metadata": "b" * 40}

        validation_owner = []
        cleanup = []
        timed_out = False
        validation_code = 1
        backend = 'docker'
        moved = False
        validated = False

        def execute(argv, cwd=None, timeout=30, env=None, **kwargs):
            nonlocal validated
            if argv[0] == "docker":
                cleanup.append(argv)
                self.assertEqual(argv, ["docker", "ps", "--all", "--quiet", "--filter",
                                       "label=crust.factory.run=" + validation_owner[-1]])
                return (0, "")
            if argv[0] == "git":
                return (0, "" if argv[1] == "status" else main + "\n")
            if argv[0] == "gh" and argv[1:3] == ["pr", "list"]:
                branch = argv[argv.index("--head") + 1]
                kind = "implementation" if branch.startswith("feat/") else "metadata"
                marker = f"<!-- crust-factory-delivery:v1 issue=1001 kind={kind} -->"
                return (0, json.dumps([{
                    "body": marker, "state": "MERGED", "mergedAt": "2026-12-16T00:00:00Z",
                    "isCrossRepository": False, "headRefName": branch, "baseRefName": "main",
                    "mergeCommit": {"oid": merges[kind]},
                }]))
            if argv[0] == "gh" and argv[1:3] == ["api", "repos/LesserLasagna/Crust/branches/main"]:
                return (0, json.dumps({"commit": {"sha": "d" * 40 if moved and validated else main}}))
            if argv[0] == "gh" and "compare/" in argv[2]:
                return (0, json.dumps({"status": "ahead"}))
            if argv[0] == "gh" and "contents/" in argv[2]:
                self.assertIn("?ref=" + main, argv[2])
                return (0, json.dumps({"encoding": "base64",
                                       "content": base64.b64encode(body.encode()).decode()}))
            if argv[0] == str(ROOT / "scripts/openspec"):
                validated = True
                Path(argv[argv.index("--backend-file") + 1]).write_text(backend)
                validation_owner.append(env["RDC_OWNER"])
                if timed_out:
                    raise subprocess.TimeoutExpired(argv, timeout)
                return (validation_code, "strict OpenSpec validation failed")
            raise AssertionError(f"unexpected terminal verification command: {argv}")

        with patch.object(quality_module, "run", side_effect=execute):
            with self.assertRaisesRegex(ValueError, "strict OpenSpec"):
                verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)
            self.assertEqual(len(cleanup), 1)
            timed_out = True
            with self.assertRaises(subprocess.TimeoutExpired):
                verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)
            self.assertEqual(len(cleanup), 2)
            self.assertNotEqual(validation_owner[0], validation_owner[1])
            timed_out = False
            validation_code = 0
            moved = True
            validated = False
            with self.assertRaisesRegex(ValueError, "main.*changed"):
                verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)
            moved = False
            backend = "local"
            before = len(cleanup)
            verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)
            self.assertEqual(len(cleanup), before)

    def rejects_legacy_merged_implementation_before_metadata_merge(self):
        (self.directory / "deny-metadata").touch()
        first = self.controller()
        self.assertNotEqual(first.returncode, 0)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "OPEN"])
        state["prs"][0]["body"] = "Legacy merged handoff without a delivery marker."
        (self.directory / "forge-state.json").write_text(json.dumps(state))
        (self.directory / "deny-metadata").unlink()
        resumed = self.controller()
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("delivery marker", resumed.stderr.lower())
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "OPEN"])
        self.assertFalse(state["closed"])

    def retries_closeout_after_label_audit_failure_on_closed_issue(self):
        (self.directory / "fail-audit-labels").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("audit-labels", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertIn({"name": "stage:done"}, state["labels"])
        (self.directory / "fail-audit-labels").unlink()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual(len(state["prs"]), 2)

    def retries_closeout_after_project_audit_failure_on_closed_issue(self):
        (self.directory / "fail-audit-project").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("audit-project", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        (self.directory / "fail-audit-project").unlink()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual(len(state["prs"]), 2)

    def push_branch_change(self, branch, base, path, body=None, executable=False):
        work = self.directory / f"branch-work-{branch.replace('/', '-')}"
        subprocess.run(["git", "clone", "-q", "--branch", base, str(self.remote), str(work)],
                       check=True, timeout=30)
        target = work / path
        if body is not None:
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(body)
        if executable:
            target.chmod(0o755)
        subprocess.run(["git", "-C", str(work), "add", "-A"], check=True, timeout=30)
        tree = subprocess.check_output(["git", "-C", str(work), "write-tree"], text=True, timeout=30).strip()
        parent = subprocess.check_output(["git", "-C", str(work), "rev-parse", "HEAD"], text=True, timeout=30).strip()
        commit = (f"tree {tree}\nparent {parent}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                  "committer Fixture <fixture@example.test> 0 +0000\n\nbranch fixture\n")
        head = subprocess.check_output(["git", "-C", str(work), "hash-object", "-t", "commit", "-w", "--stdin"],
                                       input=commit, text=True, timeout=30).strip()
        subprocess.run(["git", "-C", str(work), "push", "-q", "origin", f"{head}:refs/heads/{branch}"],
                       check=True, timeout=30)

    def merge_calls(self):
        calls = list(map(json.loads, (self.directory / "forge-calls.jsonl").read_text().splitlines()))
        return [call for call in calls if call[:2] == ["pr", "merge"]]

    def recovers_main_movement_while_review_is_pending(self):
        (self.directory / "stall-moved-main").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["main_refresh"], 1)

    def rejects_retargeting_before_merge_without_merging(self):
        (self.directory / "retarget-at-final-read").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("target", result.stderr)
        self.assertEqual(self.merge_calls(), [])
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])

    def merges_through_an_atomic_main_ref_update(self):
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertEqual(self.merge_calls(), [])
        git_calls = list(map(json.loads, (self.directory / "git-calls.jsonl").read_text().splitlines()))
        self.assertFalse(any("--force" in call or "-f" in call for call in git_calls))
        main_pushes = [call for call in git_calls if call[0] == "push"
                       and any(a.endswith(":refs/heads/main") for a in call)]
        updates = [next(a for a in call if a.endswith(":refs/heads/main")) for call in main_pushes]
        self.assertEqual(len(updates), 2)
        remote = ["git", "--git-dir", str(self.remote)]
        main = subprocess.check_output(remote + ["rev-parse", "main"], text=True, timeout=30).strip()
        for call, refspec in zip(main_pushes, updates):
            self.assertFalse(refspec.startswith("+"))
            pushed = refspec.split(":")[0]
            self.assertRegex(pushed, r"^[a-f0-9]{40}$")
            parents = subprocess.check_output(
                remote + ["rev-parse", f"{pushed}^1", f"{pushed}^2"], text=True, timeout=30).split()
            self.assertIn(f"--force-with-lease=refs/heads/main:{parents[0]}", call)
            self.assertEqual(parents[1], state["prs"][updates.index(refspec)]["headRefOid"])
            tree = subprocess.check_output(remote + ["rev-parse", f"{pushed}^{{tree}}"],
                                           text=True, timeout=30).strip()
            head_tree = subprocess.check_output(
                remote + ["rev-parse", f"{parents[1]}^{{tree}}"], text=True, timeout=30).strip()
            self.assertEqual(tree, head_tree)
        self.assertEqual(main, updates[-1].split(":")[0])

    def retarget_race_cannot_merge_into_another_branch(self):
        # Verification succeeds here and must not race the budget; the same budget then bounds
        # the merged readback this test waits out, so keep it short but well above one second.
        self.external_wait(10)
        (self.directory / "retarget-after-final-read").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("reconcile", result.stderr)
        self.assertEqual(self.merge_calls(), [])
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"][0]["state"], "OPEN")
        self.assertEqual(state["prs"][0]["baseRefName"], "release")
        remote = ["git", "--git-dir", str(self.remote)]
        head = state["prs"][0]["headRefOid"]
        landed = subprocess.run(remote + ["merge-base", "--is-ancestor", head, "main"], timeout=30)
        self.assertEqual(landed.returncode, 0)
        refs = subprocess.check_output(remote + ["for-each-ref", "--format=%(refname)"],
                                       text=True, timeout=30)
        self.assertNotIn("refs/heads/release", refs)
        tree = subprocess.check_output(remote + ["rev-parse", "main^{tree}"], text=True,
                                       timeout=30).strip()
        head_tree = subprocess.check_output(remote + ["rev-parse", f"{head}^{{tree}}"],
                                            text=True, timeout=30).strip()
        self.assertEqual(tree, head_tree)

    def retries_the_atomic_update_when_main_moves_under_the_push(self):
        (self.directory / "move-main-before-atomic-push").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["main_refresh"], 1)
        remote = ["git", "--git-dir", str(self.remote)]
        head = state["prs"][1]["headRefOid"]
        tree = subprocess.check_output(remote + ["rev-parse", "main^{tree}"], text=True,
                                       timeout=30).strip()
        head_tree = subprocess.check_output(remote + ["rev-parse", f"{head}^{{tree}}"],
                                            text=True, timeout=30).strip()
        self.assertEqual(tree, head_tree)

    def rejects_direct_delivery_when_required_pr_approval_is_missing(self):
        remote = ["git", "--git-dir", str(self.remote)]
        initial_main = subprocess.check_output(remote + ["rev-parse", "main"], text=True, timeout=30).strip()
        for markers in (
            ("require-human-approval",),
            ("require-human-approval", "null-review-decision"),
            ("require-codeowner-approval",),
            ("require-classic-approval",),
            ("require-last-push-approval", "approved-pr"),
            ("merge-state-blocked",),
        ):
            with self.subTest(markers=markers):
                for name in markers:
                    (self.directory / name).touch()
                result = self.controller()
                self.assertNotEqual(result.returncode, 0)
                current_main = subprocess.check_output(remote + ["rev-parse", "main"],
                                                       text=True, timeout=30).strip()
                self.assertEqual(current_main, initial_main)
                for name in markers:
                    (self.directory / name).unlink()
        for name in ("require-human-approval", "require-last-push-approval",
                     "approved-pr", "approved-last-push"):
            (self.directory / name).touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])

    def rejects_review_evidence_for_non_main_base_after_retarget(self):
        remote = ["git", "--git-dir", str(self.remote)]
        initial_main = subprocess.check_output(remote + ["rev-parse", "main"], text=True, timeout=30).strip()
        (self.directory / "release-during-wait").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("target", result.stderr.lower())
        current_main = subprocess.check_output(remote + ["rev-parse", "main"], text=True, timeout=30).strip()
        self.assertEqual(current_main, initial_main)

    def refreshes_when_main_moves_before_atomic_merge_fetch(self):
        (self.directory / "move-main-before-atomic-fetch").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["main_refresh"], 1)

    def refreshes_on_server_side_stale_ref_push_rejection(self):
        (self.directory / "server-stale-ref-push").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["main_refresh"], 1)

    def propagates_cancellation_during_merged_readback(self):
        (self.directory / "hold-merged-readback").touch()
        (self.directory / "cancel-during-merged-readback").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cancelled", result.stderr.lower())
        self.assertNotIn("reconcile", result.stderr.lower())

    def rejects_fast_forward_push_when_main_advances_to_branch_ancestor(self):
        self.push_branch_change("feat/issue-1001-issue-1001", "main", "docs/intermediate.md", "step B\n")
        (self.directory / "advance-main-to-branch-ancestor").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        ancestor = (self.directory / "advanced-ancestor-main").read_text().strip()
        git_calls = list(map(json.loads, (self.directory / "git-calls.jsonl").read_text().splitlines()))
        main_pushes = [call for call in git_calls if call[0] == "push"
                       and any(a.endswith(":refs/heads/main") for a in call)]
        # First push was pinned to A and rejected when main advanced to B (ancestor of HEAD);
        # second push pinned B for implementation, third pushed metadata.
        self.assertEqual(len(main_pushes), 3)
        self.assertNotIn(f"--force-with-lease=refs/heads/main:{ancestor}", main_pushes[0])
        self.assertIn(f"--force-with-lease=refs/heads/main:{ancestor}", main_pushes[1])
        remote = ["git", "--git-dir", str(self.remote)]
        landed_impl = next(a for a in main_pushes[1] if a.endswith(":refs/heads/main")).split(":")[0]
        first_parent = subprocess.check_output(remote + ["rev-parse", f"{landed_impl}^1"],
                                               text=True, timeout=30).strip()
        second_parent = subprocess.check_output(remote + ["rev-parse", f"{landed_impl}^2"],
                                                text=True, timeout=30).strip()
        self.assertEqual(first_parent, ancestor)
        forge_state = json.loads((self.directory / "forge-state.json").read_text())
        impl_runs = {k: v for k, v in forge_state["review_runs"].items() if k.startswith("80:")}
        # Main advanced to ancestor B, so delivery pushed a fresh head H2 to trigger a B-bound review.
        self.assertEqual(len(impl_runs), 2)
        self.assertEqual(impl_runs[f"80:{second_parent}"]["sha"], ancestor)

    def rejects_delivery_when_commit_signatures_are_required(self):
        remote = ["git", "--git-dir", str(self.remote)]
        initial_main = subprocess.check_output(remote + ["rev-parse", "main"], text=True, timeout=30).strip()
        for marker in ("require-signatures", "require-classic-signatures"):
            with self.subTest(marker=marker):
                flag = self.directory / marker
                flag.touch()
                result = self.controller()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("signature", result.stderr.lower())
                current_main = subprocess.check_output(remote + ["rev-parse", "main"],
                                                       text=True, timeout=30).strip()
                self.assertEqual(current_main, initial_main)
                flag.unlink()

    def propagates_total_budget_exhaustion_during_merged_readback(self):
        policy = self.tree / "factory/runtime-policy.json"
        settings = json.loads(policy.read_text())
        settings["total_seconds"] = 12
        settings["worker_seconds"] = 12
        settings["external_wait_seconds"] = 12
        policy.write_text(json.dumps(settings))
        subprocess.run(["git", "-C", str(self.tree), "add", "factory/runtime-policy.json"],
                       check=True, timeout=30)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"],
                                       text=True, timeout=30).strip()
        body = (f"tree {tree}\nparent {self.head}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                "committer Fixture <fixture@example.test> 0 +0000\n\ntight budget\n")
        self.head = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            input=body, text=True, timeout=30).strip()
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "refs/heads/main", self.head],
                       check=True, timeout=30)
        subprocess.run(["git", "-C", str(self.tree), "push", "-q", str(self.remote), "main"],
                       check=True, timeout=30)
        initial_main = self.head
        (self.directory / "hold-merged-readback").touch()
        result = self.controller(timeout=30)
        self.assertNotEqual(result.returncode, 0)
        current_main = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", "main"],
            text=True, timeout=30).strip()
        self.assertNotEqual(current_main, initial_main)
        self.assertTrue((self.directory / "merged-readback-polled").exists())
        self.assertIn("total execution deadline exhausted", result.stderr.lower())
        self.assertNotIn("reconcile", result.stderr.lower())

    def requires_feature_pipeline_tests_for_factory_script_changes(self):
        self.push_branch_change("feat/issue-1001-issue-1001", "main",
                                "scripts/factorylib/feature.py", "VALUE = 1\n")
        (self.directory / "failing-pipeline-tests").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("feature-specific", result.stderr)
        self.assertEqual(self.merge_calls(), [])
        (self.directory / "failing-pipeline-tests").unlink()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)

    def tampered_metadata_recovery(self, **change):
        (self.directory / "deny-metadata").touch()
        self.assertNotEqual(self.controller().returncode, 0)
        branch = "meta/issue-1001-issue-1001"
        path = "factory/work-items/WI-1001-issue-1001.md"
        body = subprocess.check_output(["git", "--git-dir", str(self.remote), "show", f"{branch}:{path}"],
                                       text=True, timeout=30)
        self.push_branch_change(branch, branch, path,
                                body + "\n\n" if change.get("trailing") else None,
                                executable=change.get("executable", False))
        (self.directory / "deny-metadata").unlink()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("metadata", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "OPEN"])
        self.assertFalse(state["closed"])

    def rejects_metadata_recovery_with_extra_trailing_bytes(self):
        self.tampered_metadata_recovery(trailing=True)

    def rejects_metadata_recovery_with_a_mode_change(self):
        self.tampered_metadata_recovery(executable=True)

    def rejects_ambiguous_work_item_identity_on_main(self):
        work = self.tree / "factory/work-items/WI-1001-issue-1001.md"
        original = work.read_text()
        for field in ("- **GitHub Issue**: `#99`\n",
                      "- **Target Branch**: `feat/issue-1001-issue-1001`\n",
                      "- **Target Branch**: `unrelated`\n"):
            with self.subTest(field=field):
                work.write_text(original + field)
                result = self.controller()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("identity", result.stderr)
                self.assertEqual(self.merge_calls(), [])

    def rejects_done_when_terminal_pr_ownership_is_ambiguous(self):
        tree = Path(self.temp.name) / "ambiguous-tree"
        work = tree / "factory/work-items/WI-019-fresh-spec.md"
        work.parent.mkdir(parents=True)
        body = ("- **Status**: `done`\n- **GitHub Issue**: `#1001`\n"
                "- **Target Branch**: `feat/issue-1001-fresh-spec`\n")
        work.write_text(body)
        main = "c" * 40
        extra = {"pr": None}

        def execute(argv, cwd=None, timeout=30, env=None, **kwargs):
            if argv[0] == "docker":
                return (0, "")
            if argv[0] == "git":
                return (0, "" if argv[1] == "status" else main + "\n")
            if argv[0] == "gh" and argv[1:3] == ["pr", "list"]:
                branch = argv[argv.index("--head") + 1]
                kind = "implementation" if branch.startswith("feat/") else "metadata"
                values = [{"number": 7, "body": f"<!-- crust-factory-delivery:v1 issue=1001 kind={kind} -->",
                           "state": "MERGED", "mergedAt": "2026-12-16T00:00:00Z",
                           "isCrossRepository": False, "headRefName": branch, "baseRefName": "main",
                           "mergeCommit": {"oid": "a" * 40}}]
                if extra["pr"] == "unmarked" and kind == "implementation":
                    values.append({"number": 8, "body": "Unmarked.", "state": "OPEN", "mergedAt": None,
                                   "isCrossRepository": False, "headRefName": branch,
                                   "baseRefName": "main", "mergeCommit": None})
                if extra["pr"] == "truncated" and kind == "implementation":
                    values += [dict(values[0], number=100 + index, state="CLOSED") for index in range(99)]
                return (0, json.dumps(values))
            if argv[0] == "gh" and argv[1:3] == ["api", "repos/LesserLasagna/Crust/branches/main"]:
                return (0, json.dumps({"commit": {"sha": main}}))
            if argv[0] == "gh" and "compare/" in argv[2]:
                return (0, json.dumps({"status": "ahead"}))
            if argv[0] == "gh" and "contents/" in argv[2]:
                return (0, json.dumps({"encoding": "base64",
                                       "content": base64.b64encode(body.encode()).decode()}))
            if argv[0] == str(ROOT / "scripts/openspec"):
                Path(argv[argv.index("--backend-file") + 1]).write_text("local")
                return (0, "")
            raise AssertionError(f"unexpected terminal verification command: {argv}")

        verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)
        for kind in ("unmarked", "truncated"):
            with self.subTest(kind=kind):
                extra["pr"] = kind
                with self.assertRaisesRegex(ValueError, "ambiguous|bound"):
                    verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)
        extra["pr"] = None
        body += "- **Target Branch**: `feat/issue-1001-fresh-spec`\n"
        work.write_text(body)
        with self.assertRaisesRegex(ValueError, "work-item metadata"):
            verify_done(tree, "LesserLasagna/Crust", 1001, "fresh-spec", execute=execute)

    def resumes_pushed_implementation_without_relaunching_its_worker(self):
        self.pushed_transition("implement")

    def resumes_pushed_spec_without_relaunching_its_worker(self):
        self.pushed_transition("spec")

    def pushed_transition(self, stage):
        shutil.rmtree(self.tree / "openspec/changes/archive")
        change = self.tree / "openspec/changes/issue-1001"
        if stage == "implement":
            for name, body in ((".openspec.yaml", "schema: spec-driven\n"), ("proposal.md", "# Proposal\n"),
                               ("design.md", "# Design\n"), ("tasks.md", "- [x] Implement.\n"),
                               ("specs/core/spec.md", "## ADDED Requirements\n")):
                (change / name).parent.mkdir(parents=True, exist_ok=True)
                (change / name).write_text(body)
        work = self.tree / "factory/work-items/WI-1001-issue-1001.md"
        work.write_text(work.read_text().replace("`score`", "`spec`" if stage == "implement" else "`triage`"))
        subprocess.run(["git", "-C", str(self.tree), "add", "-A"], check=True, timeout=30)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"], text=True, timeout=30).strip()
        commit = (f"tree {tree}\nparent {self.head}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                  "committer Fixture <fixture@example.test> 0 +0000\n\nactive change fixture\n")
        self.head = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            input=commit, text=True, timeout=30).strip()
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "refs/heads/main", self.head],
                       check=True, timeout=30)
        subprocess.run(["git", "-C", str(self.tree), "push", "-q", str(self.remote), "main"],
                       check=True, timeout=30)
        openspec = self.directory / "openspec"
        openspec.write_text("#!/bin/sh\nif [ \"$1\" = archive ]; then\n  mkdir -p openspec/changes/archive\n"
                            "  mv \"openspec/changes/$2\" \"openspec/changes/archive/2026-12-17-$2\"\nfi\n")
        (self.directory / "mode").write_text(f"{stage}-valid")
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": f"stage:{stage}"})
        state_path.write_text(json.dumps(state))
        intake = self.directory / "intake"
        intake.write_text("#!/bin/sh\nexit 0\n")
        intake.chmod(0o755)
        self.env["FACTORY_INTAKE_BIN"] = str(intake)
        next_stage = "score" if stage == "implement" else "implement"
        failure = self.directory / f"fail-{next_stage}-label"
        failure.touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == stage for call in calls), 1)
        failure.unlink()
        if stage == "implement":
            (self.directory / "mode").unlink()
        else:
            (self.directory / "mode").write_text("implement-valid")
        second = self.controller(timeout=60)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == stage for call in calls), 1)
        if stage == "implement":
            self.assertEqual(second.returncode, 0, second.stderr)
            self.assertTrue(json.loads(state_path.read_text())["closed"])
        else:
            # The resumed transition reaches implementation without re-running triage or spec.
            self.assertEqual([call["context"]["stage"] for call in calls][:3],
                             ["triage", "spec", "implement"], second.stderr)
            self.assertEqual(sum(call["context"]["stage"] == "triage" for call in calls), 1)
        patches = [call[-1] for call in map(json.loads, (self.directory / "forge-calls.jsonl")
                                            .read_text().splitlines())
                   if call[:3] == ["api", "--method", "PATCH"]]
        reason = ("Controller requires current-tip full gate" if stage == "implement"
                  else "Controller verified complete OpenSpec admission")
        self.assertTrue(any(f'"reason": "{reason}"' in body
                            and f'"stage": "{next_stage}"' in body for body in patches))

    def rejects_recovered_merge_whose_head_advanced_after_verification(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller()
        self.assertNotEqual(first.returncode, 0)
        self.assertIn("atomic", first.stderr)
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, branch, "UNVERIFIED.txt", "unverified change\n")
        advanced = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        impl_pr = state["prs"][0]
        base_before = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", "main"], text=True, timeout=30).strip()
        subprocess.run(["git", "--git-dir", str(self.remote), "update-ref", "refs/heads/main", advanced],
                       check=True, timeout=30)
        impl_pr.update(state="MERGED", mergedAt="2026-12-16T00:00:00Z",
                       headRefOid=advanced, mergeCommit={"oid": advanced}, baseRefOid=base_before)
        state_path.write_text(json.dumps(state))
        (self.directory / "deny-atomic-push").unlink()
        resumed = self.controller()
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("unverified", resumed.stderr.lower())
        self.assertFalse(json.loads(state_path.read_text()).get("closed", False))

    def rejects_recovered_metadata_merge_whose_head_advanced_after_verification(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller()
        self.assertNotEqual(first.returncode, 0)
        self.assertIn("atomic", first.stderr)
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        impl_pr = state["prs"][0]
        subprocess.run(
            [str(self.forge), "pr", "merge", str(impl_pr["number"]), "--squash",
             "--match-head-commit", impl_pr["headRefOid"], "--subject", "Verified implementation merge"],
            env=self.env, check=True, capture_output=True, text=True, timeout=10)
        second = self.controller()
        self.assertNotEqual(second.returncode, 0)
        self.assertIn("atomic", second.stderr)
        meta_branch = "meta/issue-1001-issue-1001"
        self.push_branch_change(meta_branch, meta_branch, "UNVERIFIED-META.txt", "extra\n")
        advanced = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", meta_branch], text=True, timeout=30).strip()
        state = json.loads(state_path.read_text())
        meta_pr = next(pr for pr in state["prs"] if pr["headRefName"] == meta_branch)
        base_before = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", "main"], text=True, timeout=30).strip()
        subprocess.run(["git", "--git-dir", str(self.remote), "update-ref", "refs/heads/main", advanced],
                       check=True, timeout=30)
        meta_pr.update(state="MERGED", mergedAt="2026-12-16T00:00:00Z",
                       headRefOid=advanced, mergeCommit={"oid": advanced}, baseRefOid=base_before)
        state_path.write_text(json.dumps(state))
        (self.directory / "deny-atomic-push").unlink()
        resumed = self.controller()
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("unverified", resumed.stderr.lower())
        self.assertFalse(json.loads(state_path.read_text()).get("closed", False))

    def recovers_squash_merged_pr_when_implementation_branch_was_deleted(self):
        (self.directory / "externally-merge-at-final-read").touch()
        (self.directory / "delete-merged-branch").touch()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        branch = "feat/issue-1001-issue-1001"
        ref_check = subprocess.run(
            ["git", "--git-dir", str(self.remote), "show-ref", "--verify", "--quiet", f"refs/heads/{branch}"],
            timeout=30)
        self.assertNotEqual(ref_check.returncode, 0, "deleted squash-merged branch was recreated on origin")
        impl_head = state["prs"][0]["headRefOid"]
        self.assertIn(f'"head": "{impl_head}"', state["comments"][0]["body"])

    def rejects_closeout_when_another_repository_issue_fails_label_audit(self):
        (self.directory / "noncompliant-second-issue").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("audit-labels", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        (self.directory / "noncompliant-second-issue").unlink()
        retried = self.controller()
        self.assertEqual(retried.returncode, 0, retried.stderr)

    def requires_feature_pipeline_tests_for_unicode_factory_script_paths(self):
        self.push_branch_change("feat/issue-1001-issue-1001", "main",
                                "scripts/tests/café.py", "VALUE = 1\n")
        (self.directory / "failing-pipeline-tests").touch()
        result = self.controller()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("feature-specific", result.stderr)
        self.assertEqual(self.merge_calls(), [])
        (self.directory / "failing-pipeline-tests").unlink()
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)

    def cleans_owned_validation_containers_on_sigterm_in_factory_delivery(self):
        result = self.controller()
        self.assertEqual(result.returncode, 0, result.stderr)
        verified_main = self.directory / "verified-main"
        subprocess.run(["git", "clone", "-q", "--branch", "main", str(self.remote), str(verified_main)],
                       check=True, timeout=30)
        pidfile = self.directory / "openspec-sigterm.pid"
        docker_calls = self.directory / "delivery-docker-calls.jsonl"
        fake_docker = self.directory / "fake-docker-sigterm"
        removed_flag = self.directory / "delivery-docker-removed"
        fake_docker.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, pathlib, sys, time\n"
            "args = sys.argv[1:]\n"
            f"with pathlib.Path({str(docker_calls)!r}).open('a') as s: s.write(json.dumps(args) + '\\n')\n"
            f"removed = pathlib.Path({str(removed_flag)!r})\n"
            "if args[:1] == ['ps']:\n"
            "    if not removed.exists():\n"
            "        print('0123456789ab')\n"
            "elif args[:1] == ['rm']:\n"
            "    removed.touch()\n"
            "    sys.exit(0)\n"
            "else:\n"
            f"    pathlib.Path({str(pidfile)!r}).write_text(str(os.getpid()))\n"
            "    time.sleep(30)\n"
        )
        fake_docker.chmod(0o755)
        shim_bin = self.directory / "shim-bin"
        shim_bin.mkdir()
        for tool in ("git", "sh", "bash", "env", "id", "python3", "mktemp", "dirname", "basename",
                     "pwd", "cat", "rm", "tr", "head", "cut", "sed", "grep", "awk"):
            found = shutil.which(tool)
            if found:
                (shim_bin / tool).symlink_to(found)
        (shim_bin / "docker").symlink_to(fake_docker)
        env = {**self.env, "FACTORY_DOCKER_BIN": str(fake_docker),
               "FACTORY_GH_BIN": str(self.forge), "PATH": str(shim_bin)}
        env.pop("RDC_OWNER", None)
        env.pop("FACTORY_OPENSPEC_BIN", None)
        process = subprocess.Popen(
            [sys.executable, "-B", str(ROOT / "scripts/factory-delivery"), "done",
             "--tree", str(verified_main), "--repo", "LesserLasagna/Crust",
             "--issue", "1001", "--slug", "issue-1001"],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            start_new_session=True,
        )
        self.addCleanup(lambda: process.poll() is None and process.kill())
        deadline = time.monotonic() + 10
        while not pidfile.exists() and time.monotonic() < deadline:
            if process.poll() is not None:
                out, err = process.communicate(timeout=5)
                self.fail(f"factory-delivery exited early ({process.returncode}): {out}{err}")
            time.sleep(0.02)
        self.assertTrue(pidfile.exists(), "docker validation backend did not start in time")
        child_pid = int(pidfile.read_text())
        process.send_signal(signal.SIGTERM)
        out, err = process.communicate(timeout=15)
        self.assertEqual(process.returncode, 128 + signal.SIGTERM, out + err)
        deadline = time.monotonic() + 5
        while Path(f"/proc/{child_pid}").exists() and time.monotonic() < deadline:
            time.sleep(0.02)
        self.assertFalse(Path(f"/proc/{child_pid}").exists())
        recorded = list(map(json.loads, docker_calls.read_text().splitlines()))
        self.assertTrue(any(call == ["rm", "--force", "0123456789ab"] for call in recorded),
                        f"expected owned container cleanup in {recorded}")

    def revises_and_delivers_when_handoff_resume_scorers_request_revision(self):
        # Publish an existing open handoff PR first, then resume with a scorer rejection on that head.
        (self.directory / "deny-atomic-push").touch()
        first = self.controller()
        self.assertNotEqual(first.returncode, 0)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["OPEN"])
        (self.directory / "deny-atomic-push").unlink()
        (self.directory / "mode").write_text("revise-until-marker")
        resumed = self.controller(timeout=60)
        self.assertEqual(resumed.returncode, 0, resumed.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        impl_calls = [call for call in calls if call["context"]["stage"] == "implement"]
        self.assertEqual(len(impl_calls), 1)
        self.assertIn("Resolve handoff finding on README.md.", impl_calls[0]["context"]["feedback"])
        self.assertIn("openspec/changes/archive/", impl_calls[0]["context"]["feedback"])

    def exhausts_persisted_revision_budget_during_handoff_resume_without_extra_launches(self):
        (self.directory / "mode").write_text("revision-loop")
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        self.assertIn("revision budget exhausted", first.stderr)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 3)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 3)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"], [])
        second = self.controller(timeout=60)
        self.assertNotEqual(second.returncode, 0)
        self.assertIn("revision budget exhausted", second.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 3)

    def revises_during_partial_handoff_transition_recovery(self):
        (self.directory / "mode").write_text("revise-until-marker")
        self.partial_transition("score", "handoff")
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        patches = [call[-1] for call in map(json.loads, (self.directory / "forge-calls.jsonl").read_text().splitlines())
                   if call[:3] == ["api", "--method", "PATCH"]]
        self.assertTrue(any('"stage": "handoff"' in body
                            and '"reason": "Both independent current-head scorer records approve"' in body
                            for body in patches))
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        impl_calls = [call for call in calls if call["context"]["stage"] == "implement"]
        self.assertEqual(len(impl_calls), 1)
        self.assertIn("Resolve handoff finding on README.md.", impl_calls[0]["context"]["feedback"])

    def does_not_launch_implementation_worker_when_metadata_scorers_request_revision(self):
        (self.directory / "mode").write_text("metadata-scorer-revise")
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("requires revision", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED"])
        self.assertFalse(state["closed"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 0)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def rejects_handoff_revision_that_corrupts_work_item_status_before_commit(self):
        (self.directory / "mode").write_text("revise-corrupt-status")
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("at handoff", result.stderr)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"], [])

    def rejects_handoff_revision_that_adds_unquoted_duplicate_status_before_commit(self):
        (self.directory / "mode").write_text("revise-duplicate-unquoted-status")
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("at handoff", result.stderr)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"], [])

    def rejects_partial_handoff_active_change_revision_with_unchecked_tasks_before_commit(self):
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, "main", "openspec/changes/issue-1001/tasks.md", "- [ ] incomplete task\n")
        before_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        intake = self.directory / "intake"
        intake.write_text("#!/bin/sh\nexit 0\n")
        intake.chmod(0o755)
        self.env["FACTORY_INTAKE_BIN"] = str(intake)
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "mode").write_text("revise-until-marker")
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("incomplete", result.stderr)
        after_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        self.assertEqual(after_head, before_head)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)

    def revises_during_partial_handoff_recovery_from_legacy_work_item_marker(self):
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, "main", "NOTES.txt", "partial handoff fixture\n")
        head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        base = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", "main"], text=True, timeout=30).strip()
        structured = json.dumps({
            "version": 1, "repository": "LesserLasagna/Crust", "issue": 1001,
            "slug": "issue-1001", "work_item": "WI-1001", "actor": "maintainer",
            "base": base, "head": head, "branch": branch, "stage": "score",
            "delivery_pr": None, "metadata_pr": None,
            "attempts": {"revision": 0, "main_refresh": 0},
            "evidence": [], "blocker": None, "revision": 1,
            "reason": None, "transition": None, "verified": {},
        })
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": (
                "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=- -->\n"
                f"<!-- crust-factory-state:v1 {structured} -->\n"
            ),
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "mode").write_text("revise-until-marker")
        result = self.controller(timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads(state_path.read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)

    def preserves_gate_verified_refresh_head_when_revision_worker_is_interrupted(self):
        branch = "feat/issue-1001-issue-1001"
        # First create an open handoff PR on the original main.
        (self.directory / "deny-atomic-push").touch()
        initial = self.controller(timeout=60)
        self.assertNotEqual(initial.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        # Simulate two prior main refreshes so the next refresh is the final allowed attempt.
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        for comment in state["comments"]:
            if "<!-- crust-factory-state:v1 " in comment["body"]:
                prefix, rest = comment["body"].split("<!-- crust-factory-state:v1 ", 1)
                payload_text, suffix = rest.split(" -->", 1)
                payload = json.loads(payload_text)
                payload["attempts"]["main_refresh"] = 2
                comment["body"] = f"{prefix}<!-- crust-factory-state:v1 {json.dumps(payload)} -->{suffix}"
        state_path.write_text(json.dumps(state))
        # Advance main so refresh must integrate it; approve original head, reject integrated head, fail worker once.
        self.push_branch_change("main", "main", "MAIN.txt", "moved main\n")
        moved_main = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", "main"], text=True, timeout=30).strip()
        (self.directory / "fail-implement-once").touch()
        (self.directory / "mode").write_text("revise-integrated-main-fail-once")
        interrupted = self.controller(timeout=60)
        self.assertNotEqual(interrupted.returncode, 0)
        # Gate-verified integrated head must already be pushed to origin/branch before worker launch.
        remote_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        ancestry = subprocess.run(
            ["git", "--git-dir", str(self.remote), "merge-base", "--is-ancestor", moved_main, remote_head],
            timeout=30)
        self.assertEqual(ancestry.returncode, 0)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"], {"revision": 1, "main_refresh": 3})
        # Resuming must NOT exhaust main_refresh; it rescores the integrated head and finishes within revision budget.
        resumed = self.controller(timeout=60)
        self.assertEqual(resumed.returncode, 0, resumed.stderr)
        state = json.loads(state_path.read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"], {"revision": 2, "main_refresh": 3})

    def rejects_partial_handoff_active_change_revision_with_conflicting_archive_before_commit(self):
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, "main", "openspec/changes/issue-1001/tasks.md", "- [x] completed task\n")
        before_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        intake = self.directory / "intake"
        intake.write_text("#!/bin/sh\nexit 0\n")
        intake.chmod(0o755)
        self.env["FACTORY_INTAKE_BIN"] = str(intake)
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "mode").write_text("revise-until-marker")
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("coexist", result.stderr)
        after_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        self.assertEqual(after_head, before_head)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)

    def rejects_partial_handoff_active_change_without_spec_admission_before_worker_launch(self):
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, "main", "openspec/changes/issue-1001/tasks.md", "- [x] completed task\n")
        before_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "mode").write_text("revise-until-marker")
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("factory-intake", result.stderr)
        after_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        self.assertEqual(after_head, before_head)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 0)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def resolves_branch_local_work_item_during_legacy_partial_handoff_revision_and_second_resume(self):
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, "main", "NOTES.txt", "branch-only work-item fixture\n")
        # Remove the work-item from main so it exists only on the feature branch.
        (self.tree / "factory/work-items/WI-1001-issue-1001.md").unlink()
        subprocess.run(["git", "-C", str(self.tree), "add", "-A"], check=True, timeout=30)
        tree = subprocess.check_output(["git", "-C", str(self.tree), "write-tree"], text=True, timeout=30).strip()
        commit = (f"tree {tree}\nparent {self.head}\nauthor Fixture <fixture@example.test> 0 +0000\n"
                  "committer Fixture <fixture@example.test> 0 +0000\n\nremove work item from main\n")
        self.head = subprocess.check_output(
            ["git", "-C", str(self.tree), "hash-object", "-t", "commit", "-w", "--stdin"],
            input=commit, text=True, timeout=30).strip()
        subprocess.run(["git", "-C", str(self.tree), "update-ref", "refs/heads/main", self.head],
                       check=True, timeout=30)
        subprocess.run(["git", "-C", str(self.tree), "push", "-q", str(self.remote), "main"],
                       check=True, timeout=30)
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=- -->",
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "fail-implement-once").touch()
        (self.directory / "mode").write_text("revise-until-marker-fail-once")
        interrupted = self.controller(timeout=60)
        self.assertNotEqual(interrupted.returncode, 0)
        state = json.loads(state_path.read_text())
        comment_body = state["comments"][0]["body"]
        self.assertIn("wi=WI-1001 -->", comment_body)
        self.assertIn('"work_item": "WI-1001"', comment_body)
        self.assertNotIn('"work_item": "-"', comment_body)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        # Second resume must validate the persisted checkpoint and finish delivery cleanly.
        resumed = self.controller(timeout=60)
        self.assertEqual(resumed.returncode, 0, resumed.stderr)
        state = json.loads(state_path.read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 2)

    def pauses_cleanly_on_quota_during_partial_handoff_revision(self):
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, "main", "NOTES.txt", "partial handoff quota fixture\n")
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "mode").write_text("revise-quota-402")
        self.env["FACTORY_NONFATAL_QUOTA"] = "1"
        try:
            result = self.controller(timeout=60)
        finally:
            self.env.pop("FACTORY_NONFATAL_QUOTA", None)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        state = json.loads(state_path.read_text())
        labels = {label["name"] for label in state["labels"]}
        self.assertIn("stage:blocked", labels)
        self.assertNotIn("stage:handoff", labels)
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"], [])
        comment_body = state["comments"][0]["body"]
        self.assertIn("stage=blocked slug=issue-1001 wi=WI-1001 -->", comment_body)
        self.assertIn('"stage": "blocked"', comment_body)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["stage"], "blocked")
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)

    def rejects_handoff_revision_that_adds_duplicate_work_item_for_slug_before_commit(self):
        # Normal handoff resume path
        (self.directory / "mode").write_text("revise-duplicate-work-item")
        normal = self.controller(timeout=60)
        self.assertNotEqual(normal.returncode, 0)
        self.assertIn("exactly one work-item", normal.stderr)
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"], [])
        # Partial handoff (score -> handoff) archived path
        branch = "feat/issue-1001-issue-1001"
        self.push_branch_change(branch, branch, "NOTES.txt", "duplicate wi fixture\n")
        before_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        partial = self.controller(timeout=60)
        self.assertNotEqual(partial.returncode, 0)
        self.assertIn("exactly one work-item", partial.stderr)
        after_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        self.assertEqual(after_head, before_head)
        state = json.loads(state_path.read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state["prs"], [])
        # Nonnumeric same-slug file (WI-draft-issue-1001.md) and duplicate WI-NNN ID under another slug
        for mode, expected_error in (
            ("revise-nonnumeric-work-item", "exactly one work-item"),
            ("revise-duplicate-work-item-id", "unique work-item identifier"),
            ("revise-duplicate-issue-work-item", "multiple work-items for this issue"),
        ):
            with self.subTest(mode=mode):
                state = json.loads(state_path.read_text())
                state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
                state["labels"].append({"name": "stage:handoff"})
                state["comments"] = [{
                    "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
                    "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
                }]
                state_path.write_text(json.dumps(state))
                (self.directory / "mode").write_text(mode)
                rejected = self.controller(timeout=60)
                self.assertNotEqual(rejected.returncode, 0)
                self.assertIn(expected_error, rejected.stderr)
                after_head = subprocess.check_output(
                    ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
                self.assertEqual(after_head, before_head)
                state = json.loads(state_path.read_text())
                self.assertFalse(state["closed"])
                self.assertEqual(state["prs"], [])

    def allows_distinct_work_item_slugs_sharing_a_suffix(self):
        from factorylib.delivery import Delivery
        tree = Path(self.temp.name) / "suffix-slug-tree"
        work_dir = tree / "factory/work-items"
        work_dir.mkdir(parents=True)
        other = work_dir / "WI-003-png-io.md"
        other.write_text("- **Status**: `done`\n- **GitHub Issue**: `#3`\n"
                         "- **Target Branch**: `feat/issue-3-png-io`\n")
        assigned = work_dir / "WI-033-io.md"
        assigned_body = ("- **Status**: `handoff`\n- **GitHub Issue**: `#33`\n"
                         "- **Target Branch**: `feat/issue-33-io`\n")
        assigned.write_text(assigned_body)

        class StubController:
            def __init__(self, checkout):
                self.checkout = checkout
                self.issue_number = 33
                self.state = {"work_item": "WI-033", "slug": "io", "branch": "feat/issue-33-io"}

        archive_root = tree / "openspec/changes/archive"
        unrelated_archive = archive_root / "2026-12-17-web-file-io"
        unrelated_archive.mkdir(parents=True)
        (unrelated_archive / "proposal.md").write_text("# unrelated archive\n")

        delivery = Delivery(StubController(tree), {"number": 33})
        work, body = delivery.verify_work_item_status()
        self.assertEqual(work, assigned)
        self.assertEqual(body, assigned_body)
        # Suffix-sharing unrelated archive (2026-12-17-web-file-io) must not conflict with active io.
        delivery.verify_no_conflicting_archive()
        with self.assertRaisesRegex(ValueError, "one archived specification"):
            delivery.verify_archived_spec()
        exact_archive = archive_root / "2026-12-27-io"
        exact_archive.mkdir()
        (exact_archive / "proposal.md").write_text("# io archive\n")
        delivery.verify_archived_spec()
        with self.assertRaisesRegex(ValueError, "coexist"):
            delivery.verify_no_conflicting_archive()
        duplicate_archive = archive_root / "2026-12-28-io"
        duplicate_archive.mkdir()
        (duplicate_archive / "proposal.md").write_text("# duplicate io archive\n")
        with self.assertRaisesRegex(ValueError, "one archived specification"):
            delivery.verify_archived_spec()
        shutil.rmtree(duplicate_archive)

        # Terminal verify_done() also accepts WI-033-io.md beside WI-003-png-io.md.
        done_body = assigned_body.replace("`handoff`", "`done`")
        assigned.write_text(done_body)
        main = "d" * 40

        def execute(argv, cwd=None, timeout=30, env=None, **kwargs):
            if argv[0] == "docker":
                return (0, "")
            if argv[0] == "git":
                return (0, "" if argv[1] == "status" else main + "\n")
            if argv[0] == "gh" and argv[1:3] == ["pr", "list"]:
                branch = argv[argv.index("--head") + 1]
                kind = "implementation" if branch.startswith("feat/") else "metadata"
                return (0, json.dumps([{
                    "number": 33, "body": f"<!-- crust-factory-delivery:v1 issue=33 kind={kind} -->",
                    "state": "MERGED", "mergedAt": "2026-12-27T00:00:00Z",
                    "isCrossRepository": False, "headRefName": branch, "baseRefName": "main",
                    "mergeCommit": {"oid": "e" * 40},
                }]))
            if argv[0] == "gh" and argv[1:3] == ["api", "repos/LesserLasagna/Crust/branches/main"]:
                return (0, json.dumps({"commit": {"sha": main}}))
            if argv[0] == "gh" and "compare/" in argv[2]:
                return (0, json.dumps({"status": "ahead"}))
            if argv[0] == "gh" and "contents/" in argv[2]:
                return (0, json.dumps({"encoding": "base64",
                                       "content": base64.b64encode(done_body.encode()).decode()}))
            if argv[0] == str(ROOT / "scripts/openspec"):
                Path(argv[argv.index("--backend-file") + 1]).write_text("local")
                return (0, "")
            raise AssertionError(f"unexpected command: {argv}")

        verify_done(tree, "LesserLasagna/Crust", 33, "io", execute=execute)

        # An unrelated directory whose name matches WI-NNN-<slug>.md must not abort ownership scans.
        nested_dir = work_dir / "WI-035-extra-io.md"
        nested_dir.mkdir()
        (nested_dir / "notes.md").write_text("unrelated directory artifact\n")
        assigned.write_text(assigned_body)
        self.assertEqual(delivery.verify_work_item_status(), (assigned, assigned_body))
        assigned.write_text(done_body)
        verify_done(tree, "LesserLasagna/Crust", 33, "io", execute=execute)

        # A second canonical work item claiming the same issue #33 under a distinct suffix-sharing slug
        # must be rejected by both handoff and terminal verification so recovery stays consistent.
        duplicate_issue = work_dir / "WI-034-png-io.md"
        duplicate_issue.write_text("- **Status**: `handoff`\n- **GitHub Issue**: `#33`\n"
                                   "- **Target Branch**: `feat/issue-33-png-io`\n")
        assigned.write_text(assigned_body)
        with self.assertRaisesRegex(ValueError, "multiple work-items for this issue"):
            delivery.verify_work_item_status()
        assigned.write_text(done_body)
        with self.assertRaisesRegex(ValueError, "multiple work-items for this issue"):
            verify_done(tree, "LesserLasagna/Crust", 33, "io", execute=execute)

    def rejects_main_refresh_that_introduces_duplicate_work_item_ownership_before_push(self):
        branch = "feat/issue-1001-issue-1001"
        (self.directory / "deny-atomic-push").touch()
        initial = self.controller(timeout=60)
        self.assertNotEqual(initial.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        before_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        # Advance main with a second canonical work item claiming issue #1001 under a distinct slug.
        (self.directory / "real-merge").touch()
        self.push_branch_change(
            "main", "main", "factory/work-items/WI-9999-other-slug.md",
            "- **Status**: `handoff`\n- **GitHub Issue**: `#1001`\n"
            "- **Target Branch**: `feat/issue-1001-other-slug`\n")
        resumed = self.controller(timeout=60)
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("multiple work-items for this issue", resumed.stderr)
        after_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30).strip()
        self.assertEqual(after_head, before_head)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["OPEN"])

    def revises_and_delivers_after_droid_review_auto_resolves_bot_threads(self):
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "bot-review-until-fixed").touch()
        result = self.controller(timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertEqual(state.get("thread_mutations", []), [])
        self.assertEqual(state.get("resolved_threads", []), [])
        self.assertEqual(state.get("thread_replies", []), [])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        impl_calls = [call for call in calls if call["context"]["stage"] == "implement"]
        self.assertEqual(len(impl_calls), 1)
        self.assertIn("untrusted review data", impl_calls[0]["context"]["feedback"])
        self.assertIn("(f-doc-fix)", impl_calls[0]["context"]["feedback"])

    def revises_existing_open_pr_with_droid_review_findings_on_resume(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual([pr["state"] for pr in state["prs"]], ["OPEN"])
        (self.directory / "deny-atomic-push").unlink()
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "bot-review-until-fixed").touch()
        resumed = self.controller(timeout=60)
        self.assertEqual(resumed.returncode, 0, resumed.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertEqual(state.get("thread_mutations", []), [])
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)

    def rejects_human_participated_bot_thread_without_revising_or_resolving(self):
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "bot-review-with-human-reply").touch()
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("review threads are unresolved", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state.get("thread_mutations", []), [])
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def rejects_droid_review_findings_on_metadata_pr_without_launching_worker(self):
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "bot-review-on-metadata").touch()
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("review threads are unresolved", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "OPEN"])
        self.assertEqual(state.get("thread_mutations", []), [])
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def exhausts_revision_budget_when_droid_review_findings_persist(self):
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "bot-review-always-open").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        self.assertIn("revision budget exhausted", first.stderr)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 3)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 3)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state.get("thread_mutations", []), [])
        second = self.controller(timeout=60)
        self.assertNotEqual(second.returncode, 0)
        self.assertIn("revision budget exhausted", second.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 3)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertEqual(state.get("thread_mutations", []), [])

    def fails_closed_when_bot_threads_remain_unresolved_after_clean_droid_review(self):
        for flag in ("bot-review-stale-after-clean", "bot-review-stale-dismissed", "bot-review-stale-unverified"):
            with self.subTest(flag=flag):
                marker = self.directory / flag
                marker.touch()
                try:
                    result = self.controller(timeout=60)
                finally:
                    marker.unlink()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("review threads are unresolved", result.stderr)
                state = json.loads((self.directory / "forge-state.json").read_text())
                self.assertFalse(state["closed"])
                self.assertEqual(state.get("thread_mutations", []), [])
                calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def revises_across_multiple_passes_when_more_than_twelve_findings_remain_open(self):
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "bot-review-thirteen-findings").touch()
        result = self.controller(timeout=90)
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        self.assertEqual(state.get("thread_mutations", []), [])
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        impl_calls = [call for call in calls if call["context"]["stage"] == "implement"]
        # First pass receives the 12-item cap (omitting f-item-13); second pass receives unchanged f-item-1 + f-item-13.
        self.assertEqual(len(impl_calls), 2)
        self.assertNotIn("(f-item-13)", impl_calls[0]["context"]["feedback"])
        self.assertIn("(f-item-1)", impl_calls[1]["context"]["feedback"])
        self.assertIn("(f-item-13)", impl_calls[1]["context"]["feedback"])

    def revises_open_droid_findings_under_required_approval_and_still_blocks_merge(self):
        (self.directory / "mode").write_text("droid-review-fix")
        (self.directory / "require-human-approval").touch()
        (self.directory / "bot-review-until-fixed").touch()
        result = self.controller(timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("required PR approval is missing", result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["OPEN"])
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 1)
        self.assertEqual(state.get("thread_mutations", []), [])

    def rejects_human_thread_on_existing_draft_or_adopted_pr_before_worker_launch(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state = json.loads((self.directory / "forge-state.json").read_text())
        pr = state["prs"][0]
        pr["isDraft"] = True
        pr_key = str(pr["number"])
        state.setdefault("pr_threads", {})[pr_key] = [{
            "id": "PRRT_human_draft_1",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [
                {"author": {"__typename": "User", "login": "maintainer"}, "body": "Hold off on revising."}
            ]},
        }]
        (self.directory / "forge-state.json").write_text(json.dumps(state))
        (self.directory / "mode").write_text("revise-until-marker")
        resumed = self.controller(timeout=60)
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("review threads are unresolved", resumed.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def rejects_human_thread_during_partial_handoff_and_before_repeated_scorer_retry(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        # Case 1: Human thread appearing after the first scorer revision must block the second worker launch.
        (self.directory / "mode").write_text("revision-loop")
        (self.directory / "human-reply-after-first-revision").touch()
        repeated = self.controller(timeout=60)
        self.assertNotEqual(repeated.returncode, 0)
        self.assertIn("review threads are unresolved", repeated.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 1)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 1)
        # Case 2: Partial score -> handoff recovery with a pre-existing human thread on the PR fails before launch.
        (self.directory / "human-reply-after-first-revision").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:handoff"})
        state["comments"] = [{
            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
        }]
        state_path.write_text(json.dumps(state))
        # Use revision-loop (not revise-until-marker, which approves README already modified by Case 1)
        # so score_partial_handoff deterministically raises RevisionNeeded and hits its pre-launch guard.
        (self.directory / "mode").write_text("revision-loop")
        partial = self.controller(timeout=60)
        self.assertNotEqual(partial.returncode, 0)
        self.assertIn("review threads are unresolved", partial.stderr)
        calls_after = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls_after), 1)
        state_after = json.loads(state_path.read_text())
        self.assertIn("stage=score", state_after["comments"][0]["body"])

    def rejects_revision_when_unrelated_bot_thread_is_dismissed_or_unknown(self):
        for flag in ("bot-review-mixed-dismissed", "bot-review-mixed-unknown"):
            with self.subTest(flag=flag):
                (self.directory / "mode").write_text("droid-review-fix")
                marker = self.directory / flag
                marker.touch()
                try:
                    result = self.controller(timeout=60)
                finally:
                    marker.unlink()
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("review threads are unresolved", result.stderr)
                state = json.loads((self.directory / "forge-state.json").read_text())
                self.assertFalse(state["closed"])
                self.assertEqual(state.get("thread_mutations", []), [])
                calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
                report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
                self.assertEqual(report["checkpoint"]["attempts"]["revision"], 0)

    def rejects_resume_when_existing_open_pr_has_requested_changes_without_inline_threads(self):
        from factorylib.delivery import Delivery
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        (self.directory / "changes-requested").touch()
        (self.directory / "mode").write_text("revise-until-marker")
        resumed = self.controller(timeout=60)
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("PR has requested changes", resumed.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertFalse(state["closed"])
        self.assertEqual(state.get("pr_threads", {}).get(str(state["prs"][0]["number"]), []), [])
        self.assertEqual(state.get("thread_mutations", []), [])
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
        report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
        self.assertEqual(report["checkpoint"]["attempts"]["revision"], 0)

        class StubController:
            repository = "LesserLasagna/Crust"
            state = {"work_item": "WI-001", "slug": "demo", "head": "a" * 40, "branch": "feat/issue-1-demo"}

        delivery = Delivery(StubController(), {"number": 1, "title": "demo", "body": ""})
        delivery.read_pr_threads = lambda _n: ({}, {"reviewDecision": "CHANGES_REQUESTED"}, [], [])
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            delivery.open_droid_review_revision({
                "number": 1, "state": "OPEN", "isDraft": False, "baseRefName": "main",
                "headRefOid": "a" * 40, "baseRefOid": "b" * 40,
            })

    def ignores_large_resolved_review_history_without_hitting_output_limit(self):
        (self.directory / "bot-review-large-resolved-history").touch()
        result = self.controller(timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        state = json.loads((self.directory / "forge-state.json").read_text())
        self.assertTrue(state["closed"])
        self.assertEqual([pr["state"] for pr in state["prs"]], ["MERGED", "MERGED"])
        # No unresolved threads means zero detail comment fetches were needed.
        self.assertEqual(state.get("thread_detail_fetches", 0), 0)

    def enforces_external_wait_deadline_before_review_revision(self):
        from factorylib.delivery import Delivery, ReviewRevisionNeeded
        import factorylib.delivery as delivery_mod

        class StubBudget:
            def remaining(self, _):
                return 60

        class StubController:
            repository = "LesserLasagna/Crust"
            policy = {"external_wait_seconds": 10}
            budget = StubBudget()
            state = {"work_item": "WI-001", "slug": "demo", "head": "a" * 40, "branch": "feat/issue-1-demo", "evidence": []}

            def save(self):
                raise AssertionError("save must not run after deadline")

        delivery = Delivery(StubController(), {"number": 1, "title": "demo", "body": ""})
        delivery.view = lambda _n: {"number": 1}
        ticks = iter([100.0, 111.0])
        orig_monotonic = delivery_mod.time.monotonic
        delivery_mod.time.monotonic = lambda: next(ticks)
        delivery.checks = lambda _pr, kind=None: ("revise", ReviewRevisionNeeded(["[P2] (f-1) README.md:1 Fix"]))
        try:
            with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                delivery.wait(1, kind="implementation")
        finally:
            delivery_mod.time.monotonic = orig_monotonic

    def propagates_cancellation_and_budget_exhaustion_during_resume_review_readback(self):
        from factorylib.delivery import Delivery
        from factorylib.process import BudgetExhausted, Cancelled
        import factorylib.delivery as delivery_mod

        class StubForge:
            def api(self, _):
                return []

        class StubController:
            repository = "LesserLasagna/Crust"
            forge = StubForge()
            state = {"work_item": "WI-001", "slug": "demo", "head": "a" * 40, "branch": "feat/issue-1-demo"}

        pr = {"number": 1, "state": "OPEN", "isDraft": False, "baseRefName": "main",
              "headRefOid": "a" * 40, "baseRefOid": "b" * 40}
        for exc_cls in (Cancelled, BudgetExhausted):
            with self.subTest(exc=exc_cls.__name__):
                delivery = Delivery(StubController(), {"number": 1, "title": "demo", "body": ""})
                delivery.read_pr_threads = lambda _n: ({}, {}, [], [])
                orig_details = delivery_mod.completed_review_details

                def boom(*_a, **_kw):
                    raise exc_cls("stop now")

                delivery_mod.completed_review_details = boom
                try:
                    with self.assertRaises(exc_cls):
                        delivery.open_droid_review_revision(pr)
                finally:
                    delivery_mod.completed_review_details = orig_details

    def rejects_dismissed_or_unknown_bot_thread_on_draft_pr_and_partial_handoff_before_launch(self):
        for kind in ("dismissed", "unknown"):
            with self.subTest(kind=kind):
                (self.directory / "deny-atomic-push").touch()
                first = self.controller(timeout=60)
                self.assertNotEqual(first.returncode, 0)
                (self.directory / "deny-atomic-push").unlink()
                state_path = self.directory / "forge-state.json"
                state = json.loads(state_path.read_text())
                pr = state["prs"][0]
                pr["isDraft"] = True
                pr_key = str(pr["number"])
                fid = "dismissed-1" if kind == "dismissed" else "f-unknown-draft"
                finding_json = json.dumps({
                    "id": fid, "sev": "P2", "cat": "correctness",
                    "head": pr["headRefOid"], "title": "Draft bot thread",
                })
                state.setdefault("pr_threads", {})[pr_key] = [{
                    "id": f"PRRT_bot_draft_{kind}",
                    "isResolved": False,
                    "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                        "author": {"__typename": "Bot", "login": "github-actions"},
                        "body": (
                            f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                            "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                        ),
                    }]},
                }]
                state_path.write_text(json.dumps(state))
                (self.directory / "mode").write_text("revision-loop")
                draft_res = self.controller(timeout=60)
                self.assertNotEqual(draft_res.returncode, 0)
                self.assertIn("review threads are unresolved", draft_res.stderr)
                calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
                report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
                self.assertEqual(report["checkpoint"]["attempts"]["revision"], 0)
                # Also verify partial handoff recovery fails closed on the same dismissed/unknown bot thread.
                state = json.loads(state_path.read_text())
                state["comments"] = [{
                    "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
                    "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
                }]
                state_path.write_text(json.dumps(state))
                partial_res = self.controller(timeout=60)
                self.assertNotEqual(partial_res.returncode, 0)
                self.assertIn("review threads are unresolved", partial_res.stderr)
                calls_after = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls_after), 0)
                self.tearDown()
                self.setUp()

    def rejects_bot_auto_resolved_thread_with_human_reply_while_allowing_human_resolution(self):
        for label, resolver, bot_login in (
            ("null-resolver", None, "github-actions"),
            ("user-github-actions-bot", {"__typename": "User", "login": "github-actions[bot]"}, "github-actions"),
            ("user-factory-droid-bot", {"__typename": "User", "login": "factory-droid[bot]"}, "factory-droid"),
        ):
            with self.subTest(case=label):
                (self.directory / "deny-atomic-push").touch()
                first = self.controller(timeout=60)
                self.assertNotEqual(first.returncode, 0)
                (self.directory / "deny-atomic-push").unlink()
                state_path = self.directory / "forge-state.json"
                state = json.loads(state_path.read_text())
                pr_key = str(state["prs"][0]["number"])
                state.setdefault("pr_threads", {})[pr_key] = [{
                    "id": f"PRRT_auto_resolved_human_{label}",
                    "isResolved": True,
                    "resolvedBy": resolver,
                    "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [
                        {"author": {"__typename": "Bot", "login": bot_login}, "body": "Bot finding."},
                        {"author": {"__typename": "User", "login": "maintainer"}, "body": "Wait, keep this open."},
                    ]},
                }]
                state_path.write_text(json.dumps(state))
                blocked = self.controller(timeout=60)
                self.assertNotEqual(blocked.returncode, 0)
                self.assertIn("review threads are unresolved", blocked.stderr)
                state = json.loads(state_path.read_text())
                self.assertFalse(state["closed"])
                # Truncated comment history on a non-human-resolved thread also fails closed.
                state["pr_threads"][pr_key][0]["comments"] = {
                    "pageInfo": {"hasNextPage": True},
                    "nodes": [{"author": {"__typename": "Bot", "login": bot_login}, "body": "Bot finding."}],
                }
                state_path.write_text(json.dumps(state))
                truncated = self.controller(timeout=60)
                self.assertNotEqual(truncated.returncode, 0)
                self.assertIn("review threads are unresolved", truncated.stderr)
                # Once a verified human User explicitly resolves that same thread, delivery succeeds.
                state["pr_threads"][pr_key][0]["resolvedBy"] = {"__typename": "User", "login": "maintainer"}
                state_path.write_text(json.dumps(state))
                delivered = self.controller(timeout=60)
                self.assertEqual(delivered.returncode, 0, delivered.stderr)
                state = json.loads(state_path.read_text())
                self.assertTrue(state["closed"])
                self.tearDown()
                self.setUp()

    def rejects_maintainer_veto_arriving_during_checkpoint_publication_before_worker_launch(self):
        for veto_flag, expected_err in (
            ("veto-changes-on-checkpoint", "PR has requested changes"),
            ("veto-human-thread-on-checkpoint", "review threads are unresolved"),
        ):
            for path_kind in ("revise-implementation", "partial-handoff"):
                with self.subTest(veto=veto_flag, path_kind=path_kind):
                    (self.directory / "deny-atomic-push").touch()
                    first = self.controller(timeout=60)
                    self.assertNotEqual(first.returncode, 0)
                    (self.directory / "deny-atomic-push").unlink()
                    state_path = self.directory / "forge-state.json"
                    if path_kind == "partial-handoff":
                        state = json.loads(state_path.read_text())
                        state["comments"] = [{
                            "id": 1, "user": {"login": "maintainer"}, "author_association": "OWNER",
                            "body": "<!-- crust-factory-checkpoint:v1 issue=1001 stage=score slug=issue-1001 wi=WI-1001 -->",
                        }]
                        state_path.write_text(json.dumps(state))
                    (self.directory / "mode").write_text("revision-loop")
                    (self.directory / veto_flag).touch()
                    resumed = self.controller(timeout=60)
                    self.assertNotEqual(resumed.returncode, 0)
                    self.assertIn(expected_err, resumed.stderr)
                    calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                    self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
                    self.tearDown()
                    self.setUp()

    def rejects_ordinary_score_stage_revision_when_existing_pr_has_review_objection(self):
        for objection, expected_err in (
            ("human-thread", "review threads are unresolved"),
            ("changes-requested", "PR has requested changes"),
        ):
            with self.subTest(objection=objection):
                (self.directory / "deny-atomic-push").touch()
                first = self.controller(timeout=60)
                self.assertNotEqual(first.returncode, 0)
                (self.directory / "deny-atomic-push").unlink()
                state_path = self.directory / "forge-state.json"
                state = json.loads(state_path.read_text())
                pr = state["prs"][0]
                pr["isDraft"] = True
                if objection == "human-thread":
                    state.setdefault("pr_threads", {})[str(pr["number"])] = [{
                        "id": "PRRT_score_stage_human",
                        "isResolved": False,
                        "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [
                            {"author": {"__typename": "User", "login": "maintainer"}, "body": "Hold on."}
                        ]},
                    }]
                else:
                    (self.directory / "changes-requested").touch()
                # Set issue back to ordinary stage:score with matching checkpoint so Controller.run() enters score loop.
                state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
                state["labels"].append({"name": "stage:score"})
                comment_body = state["comments"][0]["body"]
                state["comments"][0]["body"] = comment_body.replace(
                    "stage=handoff", "stage=score"
                ).replace('"stage": "handoff"', '"stage": "score"')
                state_path.write_text(json.dumps(state))
                (self.directory / "mode").write_text("revision-loop")
                resumed = self.controller(timeout=60)
                self.assertNotEqual(resumed.returncode, 0)
                self.assertIn(expected_err, resumed.stderr)
                calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
                state_after = json.loads(state_path.read_text())
                self.assertIn({"name": "stage:score"}, state_after["labels"])
                self.assertNotIn({"name": "stage:implement"}, state_after["labels"])
                report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
                self.assertEqual(report["checkpoint"]["attempts"]["revision"], 0)
                self.tearDown()
                self.setUp()

    def rejects_thread_resolved_between_list_and_detail_reads_when_human_replied(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        pr = state["prs"][0]
        pr_key = str(pr["number"])
        finding_json = json.dumps({
            "id": "f-mid-read", "sev": "P2", "cat": "correctness",
            "head": pr["headRefOid"], "title": "Mid-read thread",
        })
        state.setdefault("pr_threads", {})[pr_key] = [{
            "id": "PRRT_mid_read_1",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                "author": {"__typename": "Bot", "login": "github-actions"},
                "body": (
                    f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                    "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                ),
            }]},
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "resolve-with-human-during-detail").touch()
        blocked = self.controller(timeout=60)
        self.assertNotEqual(blocked.returncode, 0)
        self.assertIn("review threads are unresolved", blocked.stderr)
        state = json.loads(state_path.read_text())
        self.assertFalse(state["closed"])
        # When the detail read reports verified human User resolution, delivery succeeds.
        (self.directory / "resolved-by-human-during-detail").touch()
        delivered = self.controller(timeout=60)
        self.assertEqual(delivered.returncode, 0, delivered.stderr)
        state = json.loads(state_path.read_text())
        self.assertTrue(state["closed"])

    def rejects_prepush_bot_id_fallback_when_completed_current_head_review_dismisses_finding(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        pr = state["prs"][0]
        prior_head = pr["headRefOid"]
        pr_key = str(pr["number"])
        finding_json = json.dumps({
            "id": "f-doc-fix", "sev": "P2", "cat": "correctness",
            "head": prior_head, "title": "Fix README wording",
        })
        state.setdefault("pr_threads", {})[pr_key] = [{
            "id": "PRRT_prepush_dismissed_1",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                "author": {"__typename": "Bot", "login": "github-actions"},
                "body": (
                    f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                    "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                ),
            }]},
        }]
        # Put the remote branch's work-item back at score so prepare_implementation commits a new
        # local head (handoff) before quality/revise_implementation pushes it to the PR; once pushed,
        # the completed current-head review dismisses f-doc-fix while its thread remains unresolved.
        branch = "feat/issue-1001-issue-1001"
        scratch = self.directory / "prepush-scratch"
        subprocess.run(["git", "clone", str(self.remote), str(scratch)], check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "checkout", branch], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        wi = scratch / "factory/work-items/WI-1001-issue-1001.md"
        wi.write_text(wi.read_text().replace("- **Status**: `handoff`", "- **Status**: `score`"))
        subprocess.run(["git", "add", "--all"], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                        "commit", "-m", "chore: restore score status before handoff adoption"],
                       cwd=scratch, check=True, capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "push", "origin", f"HEAD:refs/heads/{branch}"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        prior_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=scratch,
                                             text=True, timeout=30).strip()
        finding_json = json.dumps({
            "id": "f-doc-fix", "sev": "P2", "cat": "correctness",
            "head": prior_head, "title": "Fix README wording",
        })
        state["pr_threads"][pr_key][0]["comments"]["nodes"][0]["body"] = (
            f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
            "<!-- factory-pr-inline-comment: run-type=droid-review -->"
        )
        old_head = pr["headRefOid"]
        state["comments"][0]["body"] = state["comments"][0]["body"].replace(old_head, prior_head)
        state_path.write_text(json.dumps(state))
        (self.directory / "dismiss-after-checkpoint-push").write_text(prior_head)
        (self.directory / "mode").write_text("revision-loop")
        resumed = self.controller(timeout=60)
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("review threads are unresolved", resumed.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
        # Confirm the checkpoint push actually advanced the PR head before the post-push veto fired.
        pushed_head = subprocess.check_output(
            ["git", "--git-dir", str(self.remote), "rev-parse", branch], text=True, timeout=30
        ).strip()
        self.assertNotEqual(pushed_head, prior_head)

    def rejects_implement_stage_resume_when_objection_arrives_during_intake(self):
        for objection, expected_err in (
            ("changes-requested", "PR has requested changes"),
            ("human-thread", "review threads are unresolved"),
        ):
            with self.subTest(objection=objection):
                (self.directory / "deny-atomic-push").touch()
                first = self.controller(timeout=60)
                self.assertNotEqual(first.returncode, 0)
                (self.directory / "deny-atomic-push").unlink()
                state_path = self.directory / "forge-state.json"
                state = json.loads(state_path.read_text())
                pr_num = state["prs"][0]["number"]
                # Recreate an active change on the branch and set issue stage back to implement.
                branch = "feat/issue-1001-issue-1001"
                scratch = self.directory / f"impl-scratch-{objection}"
                subprocess.run(["git", "clone", str(self.remote), str(scratch)], check=True,
                               capture_output=True, text=True, timeout=30)
                subprocess.run(["git", "checkout", branch], cwd=scratch, check=True,
                               capture_output=True, text=True, timeout=30)
                archive_dir = next((scratch / "openspec/changes/archive").glob("*-issue-1001"))
                active_dir = scratch / "openspec/changes/issue-1001"
                shutil.move(str(archive_dir), str(active_dir))
                for fname in ("proposal.md", "design.md", "tasks.md", ".openspec.yaml"):
                    (active_dir / fname).write_text("Complete fixture artifact.\n")
                (active_dir / "specs/core").mkdir(parents=True, exist_ok=True)
                (active_dir / "specs/core/spec.md").write_text("Complete capability fixture.\n")
                wi = scratch / "factory/work-items/WI-1001-issue-1001.md"
                wi.write_text(wi.read_text().replace("- **Status**: `handoff`", "- **Status**: `spec`"))
                subprocess.run(["git", "add", "--all"], cwd=scratch, check=True,
                               capture_output=True, text=True, timeout=30)
                subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                                "commit", "-m", "chore: restore active implement stage"], cwd=scratch,
                               check=True, capture_output=True, text=True, timeout=30)
                subprocess.run(["git", "push", "origin", f"HEAD:refs/heads/{branch}"], cwd=scratch,
                               check=True, capture_output=True, text=True, timeout=30)
                new_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=scratch,
                                                   text=True, timeout=30).strip()
                state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
                state["labels"].append({"name": "stage:implement"})
                comment_body = state["comments"][0]["body"]
                old_head = state["prs"][0]["headRefOid"]
                state["comments"][0]["body"] = (
                    comment_body.replace("stage=handoff", "stage=implement")
                    .replace('"stage": "handoff"', '"stage": "implement"')
                    .replace(old_head, new_head)
                )
                state_path.write_text(json.dumps(state))
                # Inject the maintainer objection DURING intake execution.
                intake_wrapper = self.directory / f"intake-veto-{objection}"
                intake_wrapper.write_text(
                    "#!/usr/bin/env python3\n"
                    "import json, pathlib\n"
                    f"root = pathlib.Path({str(self.directory)!r})\n"
                    "(root / 'intake-ran').touch()\n"
                    f"if {objection!r} == 'changes-requested':\n"
                    "    (root / 'changes-requested').touch()\n"
                    "else:\n"
                    "    sp = root / 'forge-state.json'\n"
                    "    st = json.loads(sp.read_text())\n"
                    f"    st.setdefault('pr_threads', {{}})[str({pr_num})] = [{{\n"
                    "        'id': 'PRRT_during_intake',\n"
                    "        'isResolved': False,\n"
                    "        'comments': {'pageInfo': {'hasNextPage': False}, 'nodes': [\n"
                    "            {'author': {'__typename': 'User', 'login': 'maintainer'}, 'body': 'Stop during intake.'}\n"
                    "        ]},\n"
                    "    }]\n"
                    "    sp.write_text(json.dumps(st))\n"
                )
                intake_wrapper.chmod(0o755)
                self.env["FACTORY_INTAKE_BIN"] = str(intake_wrapper)
                resumed = self.controller(timeout=60)
                self.assertTrue((self.directory / "intake-ran").exists(), "intake must run before final review veto")
                self.assertNotEqual(resumed.returncode, 0)
                self.assertIn(expected_err, resumed.stderr)
                calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
                self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)
                self.tearDown()
                self.setUp()

    def allows_draft_pr_with_open_bot_thread_after_scorer_revision_to_become_ready_and_await_review(self):
        for mode, expected_revisions in (
            ("revise-until-marker", 1),
            ("revise-twice-until-marker", 2),
        ):
            with self.subTest(mode=mode):
                (self.directory / "deny-atomic-push").touch()
                first = self.controller(timeout=60)
                self.assertNotEqual(first.returncode, 0)
                (self.directory / "deny-atomic-push").unlink()
                state_path = self.directory / "forge-state.json"
                state = json.loads(state_path.read_text())
                pr = state["prs"][0]
                reviewed_head = pr["headRefOid"]
                pr["isDraft"] = True
                pr_key = str(pr["number"])
                finding_json = json.dumps({
                    "id": "f-doc-fix", "sev": "P2", "cat": "correctness",
                    "head": reviewed_head, "title": "Fix README wording",
                })
                state.setdefault("pr_threads", {})[pr_key] = [{
                    "id": "PRRT_draft_bot_1",
                    "isResolved": False,
                    "finding_id": "f-doc-fix",
                    "finding_head": reviewed_head,
                    "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                        "author": {"__typename": "Bot", "login": "github-actions"},
                        "body": (
                            f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                            "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                        ),
                    }]},
                }]
                # Set issue back to stage:score so scorer requests 1 or 2 revisions on reviewed_head / draft head.
                state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
                state["labels"].append({"name": "stage:score"})
                comment_body = state["comments"][0]["body"]
                state["comments"][0]["body"] = comment_body.replace(
                    "stage=handoff", "stage=score"
                ).replace('"stage": "handoff"', '"stage": "score"')
                state_path.write_text(json.dumps(state))
                (self.directory / "skip-review-for-draft-head").write_text(reviewed_head)
                (self.directory / "mode").write_text(mode)
                delivered = self.controller(timeout=60)
                self.assertEqual(delivered.returncode, 0, delivered.stderr)
                forge_calls = [json.loads(line) for line in (self.directory / "forge-calls.jsonl").read_text().splitlines()]
                self.assertTrue(
                    any(call[:2] == ["pr", "ready"] for call in forge_calls),
                    "revised draft PR must transition ready for review and await exact-head review",
                )
                state_after = json.loads(state_path.read_text())
                self.assertTrue(state_after["closed"])
                report = json.loads((self.tree / ".reports/factory/controller-1001.json").read_text())
                self.assertEqual(report["checkpoint"]["attempts"]["revision"], expected_revisions)
                self.tearDown()
                self.setUp()

    def rejects_review_verification_errors_for_both_prepush_fallback_and_pending_draft_adoption(self):
        # Case 1: Pre-push fallback must NOT bypass a failed Actions run verification on the newly pushed head.
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        pr = state["prs"][0]
        pr_key = str(pr["number"])
        branch = "feat/issue-1001-issue-1001"
        scratch = self.directory / "verify-err-scratch"
        subprocess.run(["git", "clone", str(self.remote), str(scratch)], check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "checkout", branch], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        wi = scratch / "factory/work-items/WI-1001-issue-1001.md"
        wi.write_text(wi.read_text().replace("- **Status**: `handoff`", "- **Status**: `score`"))
        subprocess.run(["git", "add", "--all"], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                        "commit", "-m", "chore: score status for verification error check"],
                       cwd=scratch, check=True, capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "push", "origin", f"HEAD:refs/heads/{branch}"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        prior_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=scratch,
                                             text=True, timeout=30).strip()
        finding_json = json.dumps({
            "id": "f-doc-fix", "sev": "P2", "cat": "correctness",
            "head": prior_head, "title": "Fix README wording",
        })
        state.setdefault("pr_threads", {})[pr_key] = [{
            "id": "PRRT_verify_err_1",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                "author": {"__typename": "Bot", "login": "github-actions"},
                "body": (
                    f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                    "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                ),
            }]},
        }]
        old_head = pr["headRefOid"]
        state["comments"][0]["body"] = state["comments"][0]["body"].replace(old_head, prior_head)
        state_path.write_text(json.dumps(state))
        (self.directory / "dismiss-after-checkpoint-push").write_text(prior_head)
        (self.directory / "fail-actions-run-after-head").write_text(prior_head)
        (self.directory / "mode").write_text("revision-loop")
        resumed = self.controller(timeout=60)
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("forge read failed", resumed.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

        # Case 2: Pending-draft adoption must ALSO fail closed when review Actions verification fails.
        self.tearDown()
        self.setUp()
        (self.directory / "deny-atomic-push").touch()
        first2 = self.controller(timeout=60)
        self.assertNotEqual(first2.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        pr = state["prs"][0]
        pr["isDraft"] = True
        pr_key = str(pr["number"])
        finding_json = json.dumps({
            "id": "f-doc-fix", "sev": "P2", "cat": "correctness",
            "head": pr["headRefOid"], "title": "Fix README wording",
        })
        state.setdefault("pr_threads", {})[pr_key] = [{
            "id": "PRRT_verify_err_draft",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                "author": {"__typename": "Bot", "login": "github-actions"},
                "body": (
                    f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                    "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                ),
            }]},
        }]
        state_path.write_text(json.dumps(state))
        (self.directory / "fail-actions-run-lookup").touch()
        draft_blocked = self.controller(timeout=60)
        self.assertNotEqual(draft_blocked.returncode, 0)
        self.assertIn("forge read failed", draft_blocked.stderr)
        forge_calls = [json.loads(line) for line in (self.directory / "forge-calls.jsonl").read_text().splitlines()]
        self.assertFalse(
            any(call[:2] == ["pr", "ready"] for call in forge_calls),
            "failed review verification must not mark a draft PR ready",
        )

    def rejects_external_head_drift_after_checkpoint_push_before_worker_launch(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        pr = state["prs"][0]
        pr_key = str(pr["number"])
        branch = "feat/issue-1001-issue-1001"
        scratch = self.directory / "drift-scratch"
        subprocess.run(["git", "clone", str(self.remote), str(scratch)], check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "checkout", branch], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        wi = scratch / "factory/work-items/WI-1001-issue-1001.md"
        wi.write_text(wi.read_text().replace("- **Status**: `handoff`", "- **Status**: `score`"))
        subprocess.run(["git", "add", "--all"], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                        "commit", "-m", "chore: score status before external head drift"],
                       cwd=scratch, check=True, capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "push", "origin", f"HEAD:refs/heads/{branch}"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        prior_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=scratch,
                                             text=True, timeout=30).strip()
        finding_json = json.dumps({
            "id": "f-doc-fix", "sev": "P2", "cat": "correctness",
            "head": prior_head, "title": "Fix README wording",
        })
        state.setdefault("pr_threads", {})[pr_key] = [{
            "id": "PRRT_drift_1",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [{
                "author": {"__typename": "Bot", "login": "github-actions"},
                "body": (
                    f"Finding.\n<!-- droid-finding:v1 {finding_json} -->\n"
                    "<!-- factory-pr-inline-comment: run-type=droid-review -->"
                ),
            }]},
        }]
        old_head = pr["headRefOid"]
        state["comments"][0]["body"] = state["comments"][0]["body"].replace(old_head, prior_head)
        state_path.write_text(json.dumps(state))
        (self.directory / "omit-review-after-head").write_text(prior_head)
        (self.directory / "external-advance-on-checkpoint").touch()
        (self.directory / "mode").write_text("revision-loop")
        blocked = self.controller(timeout=60)
        self.assertNotEqual(blocked.returncode, 0)
        self.assertIn("PR head changed after checkpoint push", blocked.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def rejects_retargeted_implementation_pr_on_resumed_implement_stage_before_worker_launch(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        pr = state["prs"][0]
        pr["baseRefName"] = "release"
        state.setdefault("pr_threads", {})[str(pr["number"])] = [{
            "id": "PRRT_retargeted_human",
            "isResolved": False,
            "comments": {"pageInfo": {"hasNextPage": False}, "nodes": [
                {"author": {"__typename": "User", "login": "maintainer"}, "body": "Retargeted PR objection."}
            ]},
        }]
        branch = "feat/issue-1001-issue-1001"
        scratch = self.directory / "retargeted-impl-scratch"
        subprocess.run(["git", "clone", str(self.remote), str(scratch)], check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "checkout", branch], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        archive_dir = next((scratch / "openspec/changes/archive").glob("*-issue-1001"))
        active_dir = scratch / "openspec/changes/issue-1001"
        shutil.move(str(archive_dir), str(active_dir))
        for fname in ("proposal.md", "design.md", "tasks.md", ".openspec.yaml"):
            (active_dir / fname).write_text("Complete fixture artifact.\n")
        (active_dir / "specs/core").mkdir(parents=True, exist_ok=True)
        (active_dir / "specs/core/spec.md").write_text("Complete capability fixture.\n")
        wi = scratch / "factory/work-items/WI-1001-issue-1001.md"
        wi.write_text(wi.read_text().replace("- **Status**: `handoff`", "- **Status**: `spec`"))
        subprocess.run(["git", "add", "--all"], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                        "commit", "-m", "chore: restore active implement stage for retarget test"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "push", "origin", f"HEAD:refs/heads/{branch}"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        new_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=scratch,
                                           text=True, timeout=30).strip()
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:implement"})
        old_head = pr["headRefOid"]
        state["comments"][0]["body"] = (
            state["comments"][0]["body"].replace("stage=handoff", "stage=implement")
            .replace('"stage": "handoff"', '"stage": "implement"')
            .replace(old_head, new_head)
        )
        state_path.write_text(json.dumps(state))
        intake_stub = self.directory / "intake-retarget-stub"
        intake_stub.write_text("#!/bin/sh\nexit 0\n")
        intake_stub.chmod(0o755)
        self.env["FACTORY_INTAKE_BIN"] = str(intake_stub)
        blocked = self.controller(timeout=60)
        self.assertNotEqual(blocked.returncode, 0)
        self.assertIn("delivery PR identity does not match the owned branch", blocked.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def rejects_external_head_drift_after_noop_checkpoint_before_worker_launch(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        # Remote branch already equals c.state["head"], so revise_implementation takes the
        # no-op checkpoint branch (pushed=False) and calls c.publish(), during which an external
        # push advances the PR head.
        (self.directory / "bot-review-until-fixed").touch()
        (self.directory / "external-advance-on-checkpoint").touch()
        (self.directory / "mode").write_text("droid-review-fix")
        blocked = self.controller(timeout=60)
        self.assertNotEqual(blocked.returncode, 0)
        self.assertIn("PR head changed after checkpoint push", blocked.stderr)
        calls = list(map(json.loads, (self.directory / "calls.jsonl").read_text().splitlines()))
        self.assertEqual(sum(call["context"]["stage"] == "implement" for call in calls), 0)

    def rejects_blockquote_skip_banner_with_previous_review_history(self):
        head = "a" * 40
        base = "b" * 40
        state_json = json.dumps({"head": head, "base": base, "securityReviewedHead": head, "securityReviewedBase": base, "findings": []})

        class FakeForge:
            def api(self, endpoint):
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"skipped comment must not trigger Actions API lookup: {endpoint}")

            def file(self, path, ref="main"):
                return "workflow"

        for banner in (
            "> **Review skipped:** PR is unchanged.",
            "**Review skipped**: rate limit reached.",
            "### Review skipped",
        ):
            with self.subTest(banner=banner):
                comments = [{
                    "user": {"login": "github-actions[bot]"},
                    "body": (
                        f"<!-- droid-review-summary:v1 -->\n"
                        f"<!-- droid-review-completed:v1 head={head} run=101 attempt=1 -->\n"
                        f"<!-- droid-review-state:v1 {state_json} -->\n"
                        f"{banner}\n\n"
                        "## Previous review\n"
                        "Security review: no findings.\n"
                    ),
                }]
                with self.assertRaises(ReviewEvidenceMissing):
                    completed_review_details(FakeForge(), comments, head, 42, "main", base)

    def waits_through_in_progress_review_run_on_promoted_draft_and_rejects_prepush_fallback(self):
        head = "a" * 40
        base = "b" * 40
        state_open = json.dumps({
            "head": head, "base": base, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
        })
        summary_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=777 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {state_open} -->\n"
                "Security review: 1 finding.\n"
            ),
        }

        class FakeForge:
            def __init__(self, statuses):
                self.statuses = list(statuses)
                self.api_calls = []

            def api(self, endpoint):
                self.api_calls.append(endpoint)
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return [summary_comment]
                if endpoint == "actions/runs/777":
                    status = self.statuses.pop(0) if len(self.statuses) > 1 else self.statuses[0]
                    return {
                        "status": status,
                        "conclusion": "success" if status == "completed" else None,
                        "event": "pull_request",
                        "head_sha": head,
                        "path": ".github/workflows/droid-review.yml",
                        "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/777/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

            @contextlib.contextmanager
            def bounded(self, _deadline):
                yield

        # Part 1: completed_review_details distinguishes in-progress run as ReviewEvidencePending.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(FakeForge(["in_progress"]), [summary_comment], head, 42, "main", base, require_resolved=False)

        # Part 2: _await_review_evidence(promote=True) waits through in_progress -> completed without aborting.
        class StubBudget:
            def remaining(self, _cap):
                return 30.0

        class StubController:
            def __init__(self, forge):
                self.forge = forge
                self.policy = {"external_wait_seconds": 5}
                self.budget = StubBudget()
                self.state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

        forge_wait = FakeForge(["in_progress", "completed"])
        delivery = Delivery(StubController(forge_wait), {"number": 42})
        ready_calls = []
        delivery.forge = lambda *args: ready_calls.append(args)
        delivery.read_pr_threads = lambda num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        verified = delivery._await_review_evidence(42, head, promote=True, expected_base=base)
        self.assertEqual(ready_calls, [("pr", "ready", "42")])
        self.assertEqual(verified, frozenset({"f-1"}))
        self.assertGreaterEqual(forge_wait.api_calls.count("actions/runs/777"), 2)

        # Part 3: ensure_no_blocking_pr_review_state does NOT grant pre-push fallback on ReviewEvidencePending.
        forge_pending = FakeForge(["in_progress"])
        delivery_pending = Delivery(StubController(forge_pending), {"number": 42})
        delivery_pending.prs = lambda _branch: [{"number": 42, "state": "OPEN"}]
        delivery_pending.read_pr_threads = lambda num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])
        delivery_pending.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery_pending.ensure_no_blocking_pr_review_state(
                expected_head=head,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

    def rejects_human_veto_arriving_during_promoted_draft_review_verification(self):
        head = "a" * 40
        base = "b" * 40
        state_open = json.dumps({
            "head": head, "base": base, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
        })
        summary_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=778 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {state_open} -->\n"
                "Security review: 1 finding.\n"
            ),
        }

        for veto in ("human-thread", "changes-requested"):
            with self.subTest(veto=veto):
                veto_active = {"value": False}

                class FakeForge:
                    def api(self, endpoint):
                        if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                            return [summary_comment]
                        if endpoint == "actions/runs/778":
                            veto_active["value"] = True
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/778/attempts/1/jobs?per_page=100":
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                    @contextlib.contextmanager
                    def bounded(self, _deadline):
                        yield

                class StubBudget:
                    def remaining(self, _cap):
                        return 30.0

                class StubController:
                    forge = FakeForge()
                    policy = {"external_wait_seconds": 5}
                    budget = StubBudget()
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

                delivery = Delivery(StubController(), {"number": 42})
                delivery.forge = lambda *args: ""
                delivery.view = lambda num: {
                    "number": num, "state": "OPEN", "baseRefName": "main",
                    "isDraft": False, "headRefOid": head, "baseRefOid": base,
                }

                def read_threads(_num):
                    if not veto_active["value"]:
                        return head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], []
                    if veto == "human-thread":
                        return head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [{"id": "PRRT_human"}]
                    return head, {"reviewDecision": "CHANGES_REQUESTED"}, [{"finding_id": "f-1"}], []

                delivery.read_pr_threads = read_threads
                expected = "review threads are unresolved" if veto == "human-thread" else "PR has requested changes"
                with self.assertRaisesRegex(ValueError, expected):
                    delivery._await_review_evidence(42, head, promote=True, expected_base=base)

    def verifies_published_review_even_when_bot_threads_are_empty(self):
        head = "a" * 40
        base = "b" * 40
        state_clean = json.dumps({
            "head": head, "base": base, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        summary_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=779 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {state_clean} -->\n"
                "Security review: no findings.\n"
            ),
        }

        class FakeForge:
            def api(self, endpoint):
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return [summary_comment]
                if endpoint == "actions/runs/779":
                    return {
                        "status": "completed", "conclusion": "failure",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        class StubController:
            forge = FakeForge()
            policy = {"external_wait_seconds": 5}
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

        delivery = Delivery(StubController(), {"number": 42})
        delivery.prs = lambda _branch: [{"number": 42, "state": "OPEN"}]
        delivery.read_pr_threads = lambda _num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        with self.assertRaisesRegex(ValueError, "failed verification"):
            delivery.ensure_no_blocking_pr_review_state(expected_head=head)

    def rejects_promoted_draft_review_evidence_completed_after_wait_deadline(self):
        head = "a" * 40
        base = "b" * 40
        state_open = json.dumps({
            "head": head, "base": base, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
        })
        summary_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=780 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {state_open} -->\n"
                "Security review: 1 finding.\n"
            ),
        }

        class FakeForge:
            def api(self, endpoint):
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return [summary_comment]
                if endpoint == "actions/runs/780":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/780/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

            @contextlib.contextmanager
            def bounded(self, _deadline):
                yield

        class StubBudget:
            def remaining(self, _cap):
                return 30.0

        class StubController:
            forge = FakeForge()
            policy = {"external_wait_seconds": 5}
            budget = StubBudget()
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

        delivery = Delivery(StubController(), {"number": 42})
        delivery.forge = lambda *args: ""
        delivery.read_pr_threads = lambda _num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        # First call sets deadline = 100.0 + 5 = 105.0; second call passes loop entry (101.0 <= 105.0);
        # third call after completed_review_details exceeds deadline (106.0 > 105.0).
        clock = iter([100.0, 101.0, 106.0, 107.0])
        with patch("factorylib.delivery.time.monotonic", side_effect=lambda: next(clock)):
            with self.assertRaisesRegex(ValueError, "completed after wait deadline"):
                delivery._await_review_evidence(42, head, promote=True, expected_base=base)

    def rejects_maintainer_veto_arriving_during_completed_review_evidence_lookup(self):
        from factorylib.delivery import Delivery
        head = "a" * 40
        other_head = "d" * 40
        base = "b" * 40
        state_open = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
        })
        completed_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=810 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {state_open} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        for mode, veto, expected_err in (
            ("completed", "human-thread", "review threads are unresolved"),
            ("completed", "changes-requested", "PR has requested changes"),
            ("completed", "head-drift", "PR target, head, or draft state changed"),
            ("prepush-fallback", "human-thread", "review threads are unresolved"),
            ("prepush-fallback", "changes-requested", "PR has requested changes"),
        ):
            with self.subTest(mode=mode, veto=veto):
                mutated = {"done": False}

                class FakeForge:
                    def api(self, endpoint):
                        if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                            if mode == "prepush-fallback":
                                mutated["done"] = True
                                return []
                            return [completed_comment]
                        if endpoint == "actions/runs/810":
                            mutated["done"] = True
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/810/attempts/1/jobs?per_page=100":
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                class StubController:
                    forge = FakeForge()
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

                delivery = Delivery(StubController(), {"number": 42})
                delivery.prs = lambda _branch: [{"number": 42, "state": "OPEN"}]

                def read_threads(_num):
                    if mutated["done"] and veto == "human-thread":
                        return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [], [{"id": "PRRT_human"}])
                    if mutated["done"] and veto == "changes-requested":
                        return (head, {"reviewDecision": "CHANGES_REQUESTED"}, [{"finding_id": "f-1"}], [])
                    return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])

                def view_pr(num):
                    return {
                        "number": num, "state": "OPEN", "baseRefName": "main",
                        "isDraft": False,
                        "headRefOid": other_head if (mutated["done"] and veto == "head-drift") else head,
                        "baseRefOid": base,
                    }

                delivery.read_pr_threads = read_threads
                delivery.view = view_pr
                with self.assertRaisesRegex(ValueError, expected_err):
                    delivery.ensure_no_blocking_pr_review_state(
                        expected_head=head,
                        pre_push_verified_bot_ids=frozenset({"f-1"}) if mode == "prepush-fallback" else None,
                    )

    def classifies_active_droid_review_marker_as_pending_and_blocks_prepush_fallback(self):
        from factorylib.delivery import Delivery
        from factorylib.forge import ReviewEvidenceMissing, ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        active_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=820 -->\n"
                "Reviewing current head...\n"
            ),
        }

        class FakeForge:
            def __init__(self, status, conclusion=None):
                self.status = status
                self.conclusion = conclusion

            def api(self, endpoint):
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return [active_comment]
                if endpoint == "actions/runs/820":
                    return {
                        "status": self.status, "conclusion": self.conclusion,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # Active in-progress marker raises ReviewEvidencePending (never ReviewEvidenceMissing).
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge("in_progress"), [active_comment], head, 42, "main", base,
                require_resolved=False,
            )
        # Completed-success active marker without completed summary yet stays pending
        # so callers refresh the completed summary instead of taking a missing-evidence fallback.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge("completed", "success"), [active_comment], head, 42, "main", base,
                require_resolved=False,
            )
        # Failed or cancelled active marker fails closed (never ReviewEvidenceMissing).
        for conclusion in ("failure", "cancelled"):
            with self.subTest(conclusion=conclusion):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(
                        FakeForge("completed", conclusion), [active_comment], head, 42, "main", base,
                        require_resolved=False,
                    )
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        class StubController:
            forge = FakeForge("in_progress")
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

        delivery = Delivery(StubController(), {"number": 42})
        delivery.prs = lambda _branch: [{"number": 42, "state": "OPEN"}]
        delivery.read_pr_threads = lambda _num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.ensure_no_blocking_pr_review_state(
                expected_head=head,
                pre_push_verified_bot_ids=frozenset({"f-1"}),
            )

    def skips_droid_review_revision_without_charging_budget_when_findings_cleared_on_same_head(self):
        from factorylib.delivery import Delivery, ReviewRevisionNeeded
        head = "a" * 40
        base = "b" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "resolved"}],
        })
        clean_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=830 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }

        class FakeForge:
            def api(self, endpoint):
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return [clean_comment]
                if endpoint == "actions/runs/830":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/830/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        consumed = []
        workers = []

        class StubController:
            forge = FakeForge()
            repository = "owner/repo"
            issue_number = 42
            state = {"branch": "feat/issue-42-demo", "head": head, "work_item": "WI-042", "slug": "demo"}

            def consume_revision_attempt(self, *, reason=None):
                consumed.append(reason)

            def worker(self, *args, **kwargs):
                workers.append((args, kwargs))

        delivery = Delivery(StubController(), {"number": 42})
        delivery.prs = lambda _branch: [{"number": 42, "state": "OPEN"}]
        delivery.read_pr_threads = lambda _num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        stale_revision = ReviewRevisionNeeded([{"id": "f-1", "sev": "P2", "title": "Stale finding"}])
        self.assertFalse(delivery.revise_implementation(stale_revision, source="droid-review"))
        self.assertEqual(consumed, [])
        self.assertEqual(workers, [])

    def adopts_ready_pr_with_verified_stale_base_bot_threads_for_main_refresh_without_authorizing_worker(self):
        from factorylib.delivery import Delivery
        head = "a" * 40
        old_base = "b" * 40
        new_base = "c" * 40
        stale_open_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": old_base,
            "findings": [{"id": "f-stale", "sev": "P2", "state": "open"}],
        })
        stale_comment = {
            "user": {"login": "github-actions[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=840 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {stale_open_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }

        class FakeForge:
            def api(self, endpoint):
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return [stale_comment]
                if endpoint == "actions/runs/840":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": old_base}}],
                    }
                if endpoint == "actions/runs/840/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                # Current main updated droid-review.yml, while PR head still matches old_base.
                if ref == "main":
                    return "updated-main-workflow"
                if ref in (head, old_base):
                    return "historical-base-workflow"
                raise AssertionError(f"unexpected workflow ref: {ref}")

        ancestor_ok = {"value": True}

        class StubController:
            forge = FakeForge()
            git_binary = "git"
            checkout = self.tree
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

            def clean_env(self):
                return {}

            def git(self, *args):
                if args == ("fetch", "origin", "main"):
                    return ""
                raise AssertionError(f"unexpected git args: {args}")

            def execute(self, cmd, **_kw):
                if cmd[:3] == ["git", "merge-base", "--is-ancestor"]:
                    return (0 if ancestor_ok["value"] else 1, "")
                raise AssertionError(f"unexpected execute cmd: {cmd}")

        delivery = Delivery(StubController(), {"number": 42})
        delivery.prs = lambda _branch: [{"number": 42, "state": "OPEN"}]
        delivery.read_pr_threads = lambda _num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-stale"}], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": new_base,
        }
        # Adoption guard allows verified stale-base bot threads so Delivery.run() can reach bounded main refresh.
        self.assertEqual(
            delivery.ensure_no_blocking_pr_review_state(allow_stale_base_bot_threads=True),
            frozenset({"f-stale"}),
        )
        # Worker-launch guard (default) never authorizes a worker from stale-base evidence.
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.ensure_no_blocking_pr_review_state()
        # Non-ancestor reviewed base fails closed even when workflow matches.
        ancestor_ok["value"] = False
        with self.assertRaisesRegex(ValueError, "failed verification"):
            delivery.ensure_no_blocking_pr_review_state(allow_stale_base_bot_threads=True)
        ancestor_ok["value"] = True
        # Unknown/dismissed bot thread still fails closed even on stale-base adoption.
        delivery.read_pr_threads = lambda _num: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-unknown"}], [])
        with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
            delivery.ensure_no_blocking_pr_review_state(allow_stale_base_bot_threads=True)

    def rejects_resumed_implement_stage_when_pr_head_drifts_during_intake(self):
        (self.directory / "deny-atomic-push").touch()
        first = self.controller(timeout=60)
        self.assertNotEqual(first.returncode, 0)
        (self.directory / "deny-atomic-push").unlink()
        state_path = self.directory / "forge-state.json"
        state = json.loads(state_path.read_text())
        branch = "feat/issue-1001-issue-1001"
        scratch = self.directory / "impl-head-drift-scratch"
        subprocess.run(["git", "clone", str(self.remote), str(scratch)], check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "checkout", branch], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        archive_dir = next((scratch / "openspec/changes/archive").glob("*-issue-1001"))
        active_dir = scratch / "openspec/changes/issue-1001"
        shutil.move(str(archive_dir), str(active_dir))
        for fname in ("proposal.md", "design.md", "tasks.md", ".openspec.yaml"):
            (active_dir / fname).write_text("Complete fixture artifact.\n")
        (active_dir / "specs/core").mkdir(parents=True, exist_ok=True)
        (active_dir / "specs/core/spec.md").write_text("Complete capability fixture.\n")
        wi = scratch / "factory/work-items/WI-1001-issue-1001.md"
        wi.write_text(wi.read_text().replace("- **Status**: `handoff`", "- **Status**: `spec`"))
        subprocess.run(["git", "add", "--all"], cwd=scratch, check=True,
                       capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.test",
                        "commit", "-m", "chore: restore active implement stage"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        subprocess.run(["git", "push", "origin", f"HEAD:refs/heads/{branch}"], cwd=scratch,
                       check=True, capture_output=True, text=True, timeout=30)
        new_head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=scratch,
                                           text=True, timeout=30).strip()
        state["labels"] = [label for label in state["labels"] if not label["name"].startswith("stage:")]
        state["labels"].append({"name": "stage:implement"})
        comment_body = state["comments"][0]["body"]
        old_head = state["prs"][0]["headRefOid"]
        state["comments"][0]["body"] = (
            comment_body.replace("stage=handoff", "stage=implement")
            .replace('"stage": "handoff"', '"stage": "implement"')
            .replace(old_head, new_head)
        )
        state_path.write_text(json.dumps(state))
        # Advance the PR head externally DURING intake execution.
        intake_wrapper = self.directory / "intake-head-drift"
        intake_wrapper.write_text(
            "#!/usr/bin/env python3\n"
            "import pathlib, subprocess\n"
            f"scratch = pathlib.Path({str(scratch)!r})\n"
            f"branch = {branch!r}\n"
            "(scratch / 'external-drift.txt').write_text('external commit during intake\\n')\n"
            "subprocess.run(['git', 'add', 'external-drift.txt'], cwd=scratch, check=True, timeout=30)\n"
            "subprocess.run(['git', '-c', 'user.name=External', '-c', 'user.email=ext@example.test', "
            "'commit', '-m', 'chore: external push during intake'], cwd=scratch, check=True, timeout=30)\n"
            "subprocess.run(['git', 'push', 'origin', f'HEAD:refs/heads/{branch}'], cwd=scratch, check=True, timeout=30)\n"
        )
        intake_wrapper.chmod(0o755)
        self.env["FACTORY_INTAKE_BIN"] = str(intake_wrapper)
        calls_path = self.directory / "calls.jsonl"
        before_calls = len(calls_path.read_text().splitlines()) if calls_path.exists() else 0
        resumed = self.controller(timeout=60)
        self.assertNotEqual(resumed.returncode, 0)
        self.assertIn("PR head changed after checkpoint push", resumed.stderr)
        after_calls = len(calls_path.read_text().splitlines()) if calls_path.exists() else 0
        self.assertEqual(after_calls, before_calls)

    def parses_top_level_active_markers_and_enforces_session_precedence(self):
        from factorylib.forge import ReviewEvidencePending, completed_review_details
        head = "a" * 40
        older_head = "9" * 40
        base = "b" * 40
        embedded_example_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                "```markdown\n"
                f"<!-- droid-review-active:v1 head={older_head} run=800 -->\n"
                "```\n"
                f"<!-- droid-review-active:v1 head={head} run=830 -->\n"
                "Reviewing current head...\n"
            ),
        }
        old_completed_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
        })
        old_completed_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {old_completed_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        newer_active_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=830 attempt=1 -->\n"
                "Rerunning review...\n"
            ),
        }
        same_session_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {old_completed_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }

        class FakeForge:
            def __init__(self, run830_status="in_progress", run830_conclusion=None):
                self.run830_status = run830_status
                self.run830_conclusion = run830_conclusion

            def api(self, endpoint):
                if endpoint == "actions/runs/820":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/820/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint == "actions/runs/830":
                    return {
                        "status": self.run830_status, "conclusion": self.run830_conclusion,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # Embedded fenced older-head marker does not shadow real top-level current-head active marker.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(), [embedded_example_comment], head, 42, "main", base,
                require_resolved=False,
            )
        # Newer active session takes precedence over older completed summary in either API order.
        for ordered in (
            [old_completed_comment, newer_active_comment],
            [newer_active_comment, old_completed_comment],
        ):
            with self.subTest(case="pending", order=ordered[0]["body"][:40]):
                with self.assertRaises(ReviewEvidencePending):
                    completed_review_details(
                        FakeForge("in_progress", None), ordered, head, 42, "main", base,
                        require_resolved=False,
                    )
            with self.subTest(case="failed", order=ordered[0]["body"][:40]):
                with self.assertRaisesRegex(ValueError, "failed verification"):
                    completed_review_details(
                        FakeForge("completed", "failure"), ordered, head, 42, "main", base,
                        require_resolved=False,
                    )
        # Same-session active + completed markers for a completed/success run return completed details.
        run_id, state_obj, is_resolved = completed_review_details(
            FakeForge(), [same_session_comment], head, 42, "main", base,
            require_resolved=False,
        )
        self.assertEqual(run_id, 820)
        self.assertEqual(state_obj["findings"][0]["id"], "f-1")
        self.assertFalse(is_resolved)

    def rejects_droid_revision_when_findings_clear_or_pr_closes_during_checkpoint_publication(self):
        from factorylib.delivery import Delivery, ReviewRevisionNeeded
        head = "a" * 40
        base = "b" * 40
        finding_initial = [{"id": "f-1", "sev": "P2", "state": "open", "file": "a.py", "line": 1, "title": "Fix A"}]
        finding_updated = [{"id": "f-2", "sev": "P1", "state": "open", "file": "b.py", "line": 2, "title": "Fix B"}]

        for scenario in ("cleared", "closed", "updated"):
            with self.subTest(scenario=scenario):
                worker_calls = []
                published = {"count": 0}

                class StubController:
                    issue_number = 42
                    policy = {"max_revision_passes": 2, "external_wait_seconds": 5}
                    state = {
                        "branch": "feat/issue-42-demo",
                        "work_item": "WI-042",
                        "slug": "demo",
                        "head": head,
                        "reason": "previous reason",
                        "attempts": {"revision": 0, "main_refresh": 0},
                        "evidence": [],
                    }
                    def consume_revision_attempt(self, *, reason):
                        self.state["attempts"]["revision"] += 1
                        self.state["reason"] = reason
                    def git(self, *args):
                        if args[:2] == ("ls-remote", "--heads"):
                            return f"{head}\trefs/heads/feat/issue-42-demo"
                        return ""
                    def save(self):
                        pass
                    def publish(self):
                        published["count"] += 1
                    def commit(self, _msg):
                        pass
                    def revision_feedback(self, findings, *, handoff=False, source="scorer"):
                        return f"{source}:{[f['id'] for f in findings]}"
                    def worker(self, _issue, _stage, feedback=None):
                        worker_calls.append(feedback)
                        return {"ok": True}
                    def adopt(self, _result):
                        pass

                ctrl = StubController()
                delivery = Delivery(ctrl, {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN"}]
                delivery.view = lambda _n: {
                    "number": 42,
                    "state": "CLOSED" if (scenario == "closed" and published["count"] > 0) else "OPEN",
                    "isDraft": False,
                    "baseRefName": "main",
                    "headRefOid": head,
                    "baseRefOid": base,
                }
                delivery.ensure_no_blocking_pr_review_state = lambda **_kw: frozenset({"f-1"})
                delivery.commit_stage = lambda *_a, **_kw: None
                delivery.push_or_noop = lambda *_a, **_kw: False
                delivery.verify_handoff_invariants = lambda **_kw: None

                def fake_open_rev(_pr):
                    if published["count"] == 0:
                        return ReviewRevisionNeeded(finding_initial)
                    if scenario == "cleared":
                        return None
                    if scenario == "updated":
                        return ReviewRevisionNeeded(finding_updated)
                    return ReviewRevisionNeeded(finding_initial)

                delivery.open_droid_review_revision = fake_open_rev
                rev = ReviewRevisionNeeded(finding_initial)

                if scenario == "cleared":
                    self.assertFalse(delivery.revise_implementation(rev, source="droid-review"))
                    self.assertEqual(worker_calls, [])
                    self.assertEqual(ctrl.state["attempts"]["revision"], 0)
                    self.assertEqual(ctrl.state["reason"], "previous reason")
                    self.assertEqual(published["count"], 2)
                elif scenario == "closed":
                    with self.assertRaisesRegex(ValueError, "PR target, head, or draft state changed"):
                        delivery.revise_implementation(rev, source="droid-review")
                    self.assertEqual(worker_calls, [])
                else:
                    self.assertTrue(delivery.revise_implementation(rev, source="droid-review"))
                    self.assertEqual(worker_calls, ["droid-review:['f-2']"])
                    self.assertEqual(ctrl.state["attempts"]["revision"], 1)

    def rejects_draft_promotion_when_maintainer_veto_arrives_during_evidence_lookup(self):
        from factorylib.delivery import Delivery
        head = "a" * 40
        base = "b" * 40

        for veto in ("human-thread", "changes-requested", "retarget"):
            with self.subTest(veto=veto):
                mutated = []
                state_flag = {"after_comments": False}

                class FakeForge:
                    def api(self, endpoint):
                        if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                            state_flag["after_comments"] = True
                            return []
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                class StubController:
                    forge = FakeForge()
                    policy = {"external_wait_seconds": 5}
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

                delivery = Delivery(StubController(), {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN"}]
                delivery.forge = lambda *args: mutated.append(args)

                def read_threads(_num):
                    if state_flag["after_comments"] and veto == "human-thread":
                        return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [{"id": "T_human"}])
                    if state_flag["after_comments"] and veto == "changes-requested":
                        return (head, {"reviewDecision": "CHANGES_REQUESTED"}, [{"finding_id": "f-1"}], [])
                    return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])

                def view_pr(num):
                    return {
                        "number": num, "state": "OPEN",
                        "baseRefName": "release" if (state_flag["after_comments"] and veto == "retarget") else "main",
                        "isDraft": True, "headRefOid": head, "baseRefOid": base,
                    }

                delivery.read_pr_threads = read_threads
                delivery.view = view_pr
                with self.assertRaises(ValueError):
                    delivery.ensure_no_blocking_pr_review_state(promote_pending_draft=True)
                self.assertEqual(mutated, [])

    def enforces_promoted_draft_wait_deadline_transport_timeout_and_main_movement(self):
        from unittest import mock
        from factorylib.delivery import Delivery, StaleBaseDuringReviewWait
        from factorylib.forge import Forge
        head = "a" * 40
        base = "b" * 40
        moved_base = "c" * 40

        # 1. Forge.bounded caps subprocess timeout to remaining wait budget and rejects expired budget.
        seen_timeouts = []
        clock = {"now": 100.0}

        def fake_exec(cmd, timeout=30):
            seen_timeouts.append(timeout)
            return (0, "{}")

        with mock.patch("factorylib.forge.time.monotonic", side_effect=lambda: clock["now"]):
            forge = Forge("owner/repo", execute=fake_exec)
            with forge.bounded(104.5):
                forge.read("api", "repos/owner/repo")
                clock["now"] = 104.5
                with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                    forge.read("api", "repos/owner/repo")
        self.assertEqual(seen_timeouts, [4.5])

        # 2. Expired deadline after sleep stops polling before starting another read batch.
        poll_calls = []
        deliv_clock = iter([10.0, 10.5, 11.0, 16.0])

        class Budget:
            def remaining(self, _n):
                return 60.0

        class StubForge:
            def api(self, endpoint):
                if endpoint.startswith("issues/") and endpoint.endswith("/comments?per_page=100"):
                    return []
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(endpoint)

            @contextlib.contextmanager
            def bounded(self, _deadline):
                yield

        class StubController:
            forge = StubForge()
            budget = Budget()
            policy = {"external_wait_seconds": 5}
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

        delivery = Delivery(StubController(), {"number": 42})
        delivery.forge = lambda *args: None
        delivery.read_pr_threads = lambda _n: (
            poll_calls.append("threads") or (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])
        )
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": base,
        }
        with mock.patch("factorylib.delivery.time.monotonic", side_effect=deliv_clock), \
                mock.patch("factorylib.delivery.time.sleep"):
            with self.assertRaisesRegex(ValueError, "external wait budget exhausted"):
                delivery._await_review_evidence(42, head, promote=True, expected_base=base)
        self.assertEqual(len(poll_calls), 1)

        # 3. Main movement while awaiting promoted-draft review raises StaleBaseDuringReviewWait promptly.
        view_bases = iter([base, moved_base])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "baseRefName": "main",
            "isDraft": False, "headRefOid": head, "baseRefOid": next(view_bases),
        }
        with mock.patch("factorylib.delivery.time.sleep"):
            with self.assertRaises(StaleBaseDuringReviewWait) as moved_ctx:
                delivery._await_review_evidence(42, head, promote=True, expected_base=base)
        self.assertEqual(moved_ctx.exception.stale_base, base)

    def refreshes_stale_base_pr_with_bot_findings_before_scorer_revision_and_delivers(self):
        from factorylib.delivery import Delivery
        old_base = "b" * 40
        new_base = "c" * 40
        old_head = "a" * 40
        refreshed_head = "d" * 40
        events = []

        class StubQuality:
            def gate(self):
                events.append("gate")

        class StubController:
            policy = {"max_revision_passes": 2, "external_wait_seconds": 5}
            state = {
                "stage": "handoff",
                "branch": "feat/issue-42-demo",
                "work_item": "WI-042",
                "slug": "demo",
                "head": old_head,
                "attempts": {"revision": 0, "main_refresh": 0},
                "evidence": [],
            }
            def git(self, *args):
                events.append(f"git:{args[0]}")
                if args[:2] == ("rev-parse", "HEAD"):
                    return self.state["head"]
                return ""
            def quality(self):
                return StubQuality()
            def save(self):
                pass
            def publish(self, stage):
                events.append(f"publish:{stage}")

        ctrl = StubController()
        delivery = Delivery(ctrl, {"number": 42})
        delivery.prs = lambda _b: [{"number": 42, "state": "OPEN", "isDraft": False}]
        delivery.ensure_no_blocking_pr_review_state = lambda *_a, **_kw: (
            setattr(delivery, "_admitted_stale_base", old_base) or frozenset({"f-stale"})
        )
        delivery.prepare_implementation = lambda adopting=False: events.append(f"prepare:{adopting}")

        def fake_apply_refresh(stale_base=None, kind=None):
            events.append(f"apply_refresh:{stale_base}")
            ctrl.state["head"] = refreshed_head
            return new_base

        delivery._apply_main_refresh = fake_apply_refresh
        delivery.push = lambda branch, kind=None: events.append(f"push:{ctrl.state['head']}")
        delivery._await_review_evidence = lambda pr_num, expected_head, *, promote, expected_base: (
            events.append(
                f"await_review:{pr_num}:{expected_head}:promote={promote}:base={expected_base}"
            ) or frozenset()
        )
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "isDraft": False,
            "baseRefName": "main", "headRefOid": ctrl.state["head"], "baseRefOid": new_base,
        }
        delivery.open_droid_review_revision = lambda _pr: None
        delivery.quality = lambda branch=None, kind=None: events.append(f"quality:{ctrl.state['head']}") or True

        class DoneAfterQuality(Exception):
            pass

        def stop_at_merge(*_a, **_kw):
            events.append("ensure_pr")
            raise DoneAfterQuality()

        delivery.ensure_pr = stop_at_merge
        with self.assertRaises(DoneAfterQuality):
            delivery.run()
        self.assertIn(f"apply_refresh:{old_base}", events)
        self.assertIn("gate", events)
        self.assertIn(f"push:{refreshed_head}", events)
        self.assertIn(f"await_review:42:{refreshed_head}:promote=False:base={new_base}", events)
        self.assertIn(f"quality:{refreshed_head}", events)
        # Refresh + gate + push + fresh review must happen BEFORE quality/scorer can launch any worker.
        self.assertLess(
            events.index(f"await_review:42:{refreshed_head}:promote=False:base={new_base}"),
            events.index(f"quality:{refreshed_head}"),
        )

    def enforces_newer_invalid_review_precedence_reruns_and_explicit_ancestry_verifier(self):
        from factorylib.forge import ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        invalid_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-bad", "sev": "P99", "state": "open"}],
        })
        older_clean_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=820 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        newer_invalid_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=830 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {invalid_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        newer_missing_security_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=830 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Review summary without security receipt.\n"
            ),
        }
        active_attempt1_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=840 attempt=1 -->\n"
                "Reviewing...\n"
            ),
        }

        class FakeForge:
            def __init__(self, run820_attempt=1, run820_status="completed", run820_conclusion="success"):
                self.run820_attempt = run820_attempt
                self.run820_status = run820_status
                self.run820_conclusion = run820_conclusion

            def api(self, endpoint):
                if endpoint == "actions/runs/820":
                    return {
                        "status": self.run820_status, "conclusion": self.run820_conclusion,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": self.run820_attempt,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint in ("actions/runs/820/attempts/1/jobs?per_page=100", "actions/runs/830/attempts/1/jobs?per_page=100"):
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint == "actions/runs/830":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/840":
                    return {
                        "status": "in_progress", "conclusion": None,
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 2,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # 1. Newer invalid review completion (invalid findings or missing security receipt) vetoes older clean review.
        for bad_comment in (newer_invalid_comment, newer_missing_security_comment):
            for ordered in ([older_clean_comment, bad_comment], [bad_comment, older_clean_comment]):
                with self.assertRaisesRegex(ValueError, "failed verification"):
                    completed_review_details(
                        FakeForge(), ordered, head, 42, "main", base, require_resolved=False,
                    )

        # 2. Active marker at attempt 1 while run is live at rerun attempt 2 stays ReviewEvidencePending.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(), [active_attempt1_comment], head, 42, "main", base, require_resolved=False,
            )

        # 3. Completed marker at attempt 1 while run is live at rerun attempt 2 stays ReviewEvidencePending.
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                FakeForge(run820_attempt=2, run820_status="in_progress", run820_conclusion=None),
                [older_clean_comment], head, 42, "main", base, require_resolved=False,
            )

        # 4. allow_stale_base=True without an explicit trusted ancestry verifier fails closed.
        with self.assertRaisesRegex(ValueError, "trusted ancestry verifier"):
            completed_review_details(
                FakeForge(), [older_clean_comment], head, 42, "main", base,
                require_resolved=False, allow_stale_base=True,
            )

    def rejects_scorer_revision_when_open_pr_closes_during_checkpoint_publication(self):
        from factorylib.delivery import Delivery, RevisionNeeded
        head = "a" * 40
        base = "b" * 40
        worker_calls = []
        pr_state = {"open": True}

        class FakeForge:
            def api(self, endpoint):
                if endpoint == "issues/42/comments?per_page=100":
                    return []
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(endpoint)

        class StubController:
            issue_number = 42
            forge = FakeForge()
            policy = {"max_revision_passes": 2, "external_wait_seconds": 5}
            state = {
                "branch": "feat/issue-42-demo",
                "work_item": "WI-042",
                "slug": "demo",
                "head": head,
                "attempts": {"revision": 0, "main_refresh": 0},
                "evidence": [],
            }
            def consume_revision_attempt(self, *, reason):
                self.state["attempts"]["revision"] += 1
            def git(self, *args):
                if args[:2] == ("ls-remote", "--heads"):
                    return f"{head}\trefs/heads/feat/issue-42-demo"
                return ""
            def save(self):
                pass
            def publish(self):
                pr_state["open"] = False
            def worker(self, _issue, _stage, feedback=None):
                worker_calls.append(feedback)
                return {"ok": True}

        delivery = Delivery(StubController(), {"number": 42})
        delivery.prs = lambda _b: [{"number": 42, "state": "OPEN"}] if pr_state["open"] else []
        delivery.read_pr_threads = lambda _n: (head, {"reviewDecision": "REVIEW_REQUIRED"}, [], [])
        delivery.view = lambda num: {
            "number": num, "state": "OPEN" if pr_state["open"] else "CLOSED",
            "isDraft": False, "baseRefName": "main", "headRefOid": head, "baseRefOid": base,
        }
        with self.assertRaisesRegex(ValueError, "PR target, head, or draft state changed"):
            delivery.revise_implementation(RevisionNeeded(["Fix scorer issue"]), source="scorers")
        self.assertEqual(worker_calls, [])

    def rechecks_trusted_summary_freshness_in_open_droid_review_revision(self):
        from factorylib.delivery import Delivery
        head = "a" * 40
        base = "b" * 40
        open_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{
                "state": "open",
                "finding": {"id": "f-1", "severity": "P1", "title": "Bug", "body": "Fix it", "path": "a.py", "line": 1},
            }],
        })
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"state": "resolved", "finding": {"id": "f-1", "severity": "P1"}}],
        })
        open_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=910 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {open_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        clean_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=911 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        phase = {"superseded": False}

        class FakeForge:
            def api(self, endpoint):
                if endpoint == "issues/42/comments?per_page=100":
                    return [open_comment, clean_comment] if phase["superseded"] else [open_comment]
                if endpoint in ("actions/runs/910", "actions/runs/911"):
                    if endpoint == "actions/runs/910":
                        phase["superseded"] = True
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint in ("actions/runs/910/attempts/1/jobs?per_page=100", "actions/runs/911/attempts/1/jobs?per_page=100"):
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        class StubController:
            forge = FakeForge()
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo", "head": head}

        delivery = Delivery(StubController(), {"number": 42})
        delivery.read_pr_threads = lambda _n: (
            head, {"reviewDecision": "REVIEW_REQUIRED"},
            [] if phase["superseded"] else [{"finding_id": "f-1"}],
            [],
        )
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "isDraft": False,
            "baseRefName": "main", "headRefOid": head, "baseRefOid": base,
        }
        pr = {"number": 42, "state": "OPEN", "isDraft": False, "baseRefName": "main", "headRefOid": head, "baseRefOid": base}
        self.assertIsNone(delivery.open_droid_review_revision(pr))

    def rejects_late_maintainer_veto_arriving_during_final_open_droid_review_verification(self):
        from factorylib.delivery import Delivery, ReviewRevisionNeeded
        head = "a" * 40
        base = "b" * 40
        open_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{
                "state": "open",
                "finding": {"id": "f-1", "severity": "P1", "title": "Bug", "body": "Fix it", "path": "a.py", "line": 1},
            }],
        })
        open_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=920 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {open_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        for veto, expected_err in (
            ("human-thread", "review threads are unresolved"),
            ("changes-requested", "PR has requested changes"),
            ("unknown-bot-thread", "review threads are unresolved"),
        ):
            with self.subTest(veto=veto):
                run_lookups = {"count": 0}
                worker_calls = []

                class FakeForge:
                    def api(self, endpoint):
                        if endpoint == "issues/42/comments?per_page=100":
                            return [open_comment]
                        if endpoint == "actions/runs/920":
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/920/attempts/1/jobs?per_page=100":
                            run_lookups["count"] += 1
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                class StubController:
                    forge = FakeForge()
                    policy = {"revision_attempts": 2}
                    state = {
                        "branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo",
                        "head": head, "attempts": {"revision": 0, "main_refresh": 0}, "reason": None,
                    }

                    def consume_revision_attempt(self, *, reason=None):
                        self.state["attempts"]["revision"] += 1
                        self.state["reason"] = reason

                    def git(self, *args):
                        if args[:2] == ("ls-remote", "--heads"):
                            return f"{head}\trefs/heads/feat/issue-42-demo"
                        return ""

                    def save(self):
                        pass

                    def publish(self):
                        pass

                    def worker(self, *args, **kwargs):
                        worker_calls.append((args, kwargs))
                        raise AssertionError("worker must not launch after late maintainer veto")

                ctrl = StubController()
                delivery = Delivery(ctrl, {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN", "isDraft": False}]
                delivery.view = lambda num: {
                    "number": num, "state": "OPEN", "isDraft": False,
                    "baseRefName": "main", "headRefOid": head, "baseRefOid": base,
                }
                # Trigger veto specifically on the FINAL completed_review_details lookup in the
                # post-checkpoint open_droid_review_revision call (run_lookups == 6:
                # 1=pre-ensure, 2-3=pre-open_droid, 4=post-ensure, 5=post-open eval, 6=post-open final).
                def read_threads(_num):
                    if run_lookups["count"] >= 6:
                        if veto == "human-thread":
                            return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [], [{"id": "PRRT_late"}])
                        if veto == "changes-requested":
                            return (head, {"reviewDecision": "CHANGES_REQUESTED"}, [{"finding_id": "f-1"}], [])
                        return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-unknown"}], [])
                    return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])

                delivery.read_pr_threads = read_threads
                with self.assertRaisesRegex(ValueError, expected_err):
                    delivery.revise_implementation(ReviewRevisionNeeded(["stale"]), source="droid-review")
                self.assertEqual(worker_calls, [])

    def rechecks_review_evidence_after_live_refresh_before_prepush_fallback(self):
        from factorylib.delivery import Delivery
        head = "a" * 40
        base = "b" * 40
        dismissed_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{"id": "f-1", "sev": "P2", "state": "dismissed"}],
        })
        dismissed_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=930 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {dismissed_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        active_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-active:v1 head={head} run=931 attempt=1 -->\n"
                "Reviewing current head...\n"
            ),
        }
        for scenario, late_comment, expect_pass in (
            ("still-missing", None, True),
            ("completed-dismissal", dismissed_comment, False),
            ("active-review", active_comment, False),
        ):
            with self.subTest(scenario=scenario):
                refreshed = {"done": False}
                comment_reads = {"count": 0}

                class FakeForge:
                    def api(self, endpoint):
                        if endpoint == "issues/42/comments?per_page=100":
                            comment_reads["count"] += 1
                            if refreshed["done"] and late_comment is not None:
                                return [late_comment]
                            return []
                        if endpoint == "actions/runs/930":
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/930/attempts/1/jobs?per_page=100":
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint == "actions/runs/931":
                            return {
                                "status": "in_progress", "conclusion": None,
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                class StubController:
                    forge = FakeForge()
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

                delivery = Delivery(StubController(), {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN"}]

                def read_threads(_num):
                    if comment_reads["count"] >= 1:
                        refreshed["done"] = True
                    return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])

                delivery.read_pr_threads = read_threads
                delivery.view = lambda num: {
                    "number": num, "state": "OPEN", "isDraft": False,
                    "baseRefName": "main", "headRefOid": head, "baseRefOid": base,
                }
                if expect_pass:
                    result = delivery.ensure_no_blocking_pr_review_state(
                        expected_head=head,
                        pre_push_verified_bot_ids=frozenset({"f-1"}),
                    )
                    self.assertEqual(result, frozenset({"f-1"}))
                else:
                    with self.assertRaisesRegex(ValueError, "review threads are unresolved"):
                        delivery.ensure_no_blocking_pr_review_state(
                            expected_head=head,
                            pre_push_verified_bot_ids=frozenset({"f-1"}),
                        )
                self.assertGreaterEqual(comment_reads["count"], 2)

    def authenticates_incomplete_completions_and_preserves_session_precedence(self):
        from factorylib.forge import ReviewEvidenceMissing, ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        older_clean = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=940 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        missing_state_trusted = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=950 attempt=1 -->\n"
                "Security review: no findings.\n"
            ),
        }
        malformed_state_trusted = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=950 attempt=1 -->\n"
                "<!-- droid-review-state:v1 {not-json} -->\n"
                "Security review: no findings.\n"
            ),
        }
        missing_state_untrusted = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=960 attempt=1 -->\n"
                "Security review: no findings.\n"
            ),
        }

        class FakeForge:
            def api(self, endpoint):
                if endpoint in ("actions/runs/940", "actions/runs/950"):
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/960":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/other.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 999, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/940/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        # 1. Lone trusted completion missing/malformed state receipt fails closed (never ReviewEvidenceMissing).
        for incomplete in (missing_state_trusted, malformed_state_trusted):
            with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                completed_review_details(FakeForge(), [incomplete], head, 42, "main", base, require_resolved=False)
            self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 2. Newer trusted incomplete completion overrides older clean session in either order.
        for incomplete in (missing_state_trusted, malformed_state_trusted):
            for ordered in ([older_clean, incomplete], [incomplete, older_clean]):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(FakeForge(), ordered, head, 42, "main", base, require_resolved=False)
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3. Unrelated untrusted completion missing state receipt is ignored alone and cannot poison older clean run.
        with self.assertRaises(ReviewEvidenceMissing):
            completed_review_details(FakeForge(), [missing_state_untrusted], head, 42, "main", base, require_resolved=False)
        run_id, _, is_resolved = completed_review_details(
            FakeForge(), [older_clean, missing_state_untrusted], head, 42, "main", base, require_resolved=False,
        )
        self.assertEqual(run_id, 940)
        self.assertTrue(is_resolved)

    def recovers_promoted_draft_after_main_movement_in_scorer_and_partial_handoff(self):
        from factorylib.delivery import Delivery, StaleBaseDuringReviewWait
        old_base = "b" * 40
        new_base = "c" * 40
        head = "a" * 40
        refreshed_head = "d" * 40
        for refresh_kind, expected_stage in (
            ("active_change", None),
            ("partial_handoff", "score"),
            ("implementation", None),
        ):
            with self.subTest(refresh_kind=refresh_kind):
                events = []

                class StubQuality:
                    def gate(self):
                        events.append("gate")

                class StubForge:
                    def api(self, endpoint):
                        if endpoint == "issues/42/comments?per_page=100":
                            return []
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(endpoint)

                class StubController:
                    forge = StubForge()
                    git_binary = "git"
                    checkout = self.tree
                    policy = {"external_wait_seconds": 5, "main_refresh_attempts": 2}
                    state = {
                        "stage": "score" if refresh_kind == "active_change" else "handoff",
                        "branch": "feat/issue-42-demo",
                        "work_item": "WI-042",
                        "slug": "demo",
                        "head": head,
                        "attempts": {"revision": 0, "main_refresh": 0},
                        "evidence": [],
                    }

                    def clean_env(self):
                        return {}

                    def execute(self, cmd, **_kw):
                        if "merge-base" in cmd and "--is-ancestor" in cmd:
                            return (0, "")
                        raise AssertionError(cmd)

                    def quality(self):
                        return StubQuality()

                    def save(self):
                        pass

                    def publish(self, checkpoint_stage=None):
                        events.append(f"publish:{checkpoint_stage}")

                ctrl = StubController()
                delivery = Delivery(ctrl, {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN", "isDraft": True}]
                delivery.read_pr_threads = lambda _n: (
                    head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [],
                )
                delivery.view = lambda num: {
                    "number": num, "state": "OPEN", "isDraft": True,
                    "baseRefName": "main", "headRefOid": head, "baseRefOid": old_base,
                }

                def fake_apply_refresh(stale_base=None, kind=None, *, checkpoint_stage=None):
                    events.append(f"apply:{kind}:{stale_base}:{checkpoint_stage}")
                    ctrl.state["head"] = refreshed_head
                    return new_base

                delivery._apply_main_refresh = fake_apply_refresh
                delivery.push = lambda branch, kind=None, *, checkpoint_stage=None: events.append(
                    f"push:{ctrl.state['head']}:{checkpoint_stage}"
                )

                def fake_await(pr_num, expected_head, *, promote, expected_base):
                    events.append(f"await:{promote}:{expected_head}:{expected_base}")
                    if promote:
                        raise StaleBaseDuringReviewWait(old_base)
                    return frozenset({"f-1"})

                delivery._await_review_evidence = fake_await
                verified = delivery.ensure_no_blocking_pr_review_state(
                    promote_pending_draft=True, refresh_kind=refresh_kind,
                )
                self.assertEqual(verified, frozenset({"f-1"}))
                self.assertEqual(ctrl.state["head"], refreshed_head)
                self.assertEqual(events, [
                    f"await:True:{head}:{old_base}",
                    f"apply:{refresh_kind}:{old_base}:{expected_stage}",
                    "gate",
                    f"push:{refreshed_head}:{expected_stage}",
                    f"await:False:{refreshed_head}:{new_base}",
                ])

    def preserves_stale_base_retry_signal_when_main_advances_during_final_review_read(self):
        from factorylib.delivery import Delivery, StaleBaseDuringReviewWait
        old_base = "b" * 40
        new_base = "c" * 40
        newer_base = "e" * 40
        head_1 = "a" * 40
        head_2 = "d" * 40

        def make_comment(head, base, run_id):
            state_open = json.dumps({
                "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
                "findings": [{"id": "f-1", "sev": "P2", "state": "open"}],
            })
            return {
                "user": {"login": "factory-droid[bot]"},
                "body": (
                    "<!-- droid-review-summary:v1 -->\n"
                    f"<!-- droid-review-completed:v1 head={head} run={run_id} attempt=1 -->\n"
                    f"<!-- droid-review-state:v1 {state_open} -->\n"
                    "Security review: 1 finding.\n"
                ),
            }

        # 1. Advancing main during successful Actions verification triggers StaleBaseDuringReviewWait and retries.
        attempt = {"num": 0}
        after_actions = {"flag": False}

        class RetryForge:
            def api(self, endpoint):
                cur_head = head_1 if attempt["num"] == 1 else head_2
                cur_base = new_base if attempt["num"] == 1 else newer_base
                cur_run = 971 if attempt["num"] == 1 else 972
                if endpoint == "issues/42/comments?per_page=100":
                    return [make_comment(cur_head, cur_base, cur_run)]
                if endpoint == f"actions/runs/{cur_run}":
                    if attempt["num"] == 1:
                        after_actions["flag"] = True
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": cur_head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": cur_base}}],
                    }
                if endpoint == f"actions/runs/{cur_run}/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(endpoint)

            def file(self, path, ref="main"):
                return "same-workflow"

            @contextlib.contextmanager
            def bounded(self, _deadline):
                yield

        class StubBudget:
            def remaining(self, _cap):
                return 30.0

        class StubQuality:
            def gate(self):
                pass

        class StubController:
            forge = RetryForge()
            budget = StubBudget()
            policy = {"external_wait_seconds": 5}
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo", "head": head_1}

            def quality(self):
                return StubQuality()

        ctrl = StubController()
        delivery = Delivery(ctrl, {"number": 42})
        refresh_bases = []

        def fake_apply(stale_base=None, kind=None):
            attempt["num"] += 1
            refresh_bases.append(stale_base)
            if attempt["num"] == 1:
                ctrl.state["head"] = head_1
                return new_base
            after_actions["flag"] = False
            ctrl.state["head"] = head_2
            return newer_base

        delivery._apply_main_refresh = fake_apply
        delivery.push = lambda branch, kind=None: None
        delivery.read_pr_threads = lambda _n: (
            ctrl.state["head"], {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [],
        )
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "isDraft": False, "baseRefName": "main",
            "headRefOid": ctrl.state["head"],
            "baseRefOid": newer_base if (attempt["num"] == 1 and after_actions["flag"]) else (
                new_base if attempt["num"] == 1 else newer_base
            ),
        }
        verified = delivery.refresh_stale_base_pr("feat/issue-42-demo", 42, old_base)
        self.assertEqual(verified, frozenset({"f-1"}))
        self.assertEqual(refresh_bases, [old_base, new_base])

        # 2. Retargeting, head drift, draft flip, and PR closure at final read remain terminal ValueError.
        for drift, patch_view in (
            ("retarget", {"baseRefName": "release"}),
            ("head-drift", {"headRefOid": head_2}),
            ("closed", {"state": "CLOSED"}),
            ("draft", {"isDraft": True}),
        ):
            with self.subTest(drift=drift):
                attempt["num"] = 1
                after_actions["flag"] = False
                ctrl.state["head"] = head_1
                delivery.view = lambda num, pv=patch_view: {
                    "number": num, "state": "OPEN", "isDraft": False, "baseRefName": "main",
                    "headRefOid": head_1, "baseRefOid": new_base,
                    **(pv if after_actions["flag"] else {}),
                }
                with self.assertRaises(ValueError) as ctx:
                    delivery._await_review_evidence(42, head_1, promote=False, expected_base=new_base)
                self.assertNotIsInstance(ctx.exception, StaleBaseDuringReviewWait)

    def propagates_terminal_review_verification_and_actions_errors_through_revision_and_wait(self):
        from factorylib.delivery import Delivery, Pending, ReviewRevisionNeeded
        head = "a" * 40
        base = "b" * 40
        self.assertFalse(hasattr(ReviewRevisionNeeded(["finding"]), "open_finding_ids"))

        open_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [{
                "state": "open",
                "finding": {"id": "f-1", "severity": "P1", "title": "Bug", "body": "Fix it", "path": "a.py", "line": 1},
            }],
        })
        open_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=980 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {open_state} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        broken_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=981 attempt=1 -->\n"
                "Security review: no findings.\n"
            ),
        }

        for failure_mode, expected_msg in (
            ("actions-error", "Actions API 403 forbidden"),
            ("terminal-verification", "failed verification"),
        ):
            with self.subTest(failure_mode=failure_mode):
                reads = {"comments": 0}

                class FakeForge:
                    def api(self, endpoint):
                        if endpoint == "issues/42/comments?per_page=100":
                            reads["comments"] += 1
                            if reads["comments"] == 1:
                                return [open_comment]
                            return [open_comment, broken_comment] if failure_mode == "terminal-verification" else [open_comment]
                        if endpoint == "actions/runs/980":
                            if reads["comments"] >= 2 and failure_mode == "actions-error":
                                raise ValueError("Actions API 403 forbidden")
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/981":
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/980/attempts/1/jobs?per_page=100":
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(endpoint)

                    def file(self, path, ref="main"):
                        return "same-workflow"

                class StubController:
                    forge = FakeForge()
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo", "head": head}

                delivery = Delivery(StubController(), {"number": 42})
                delivery.read_pr_threads = lambda _n: (
                    head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [],
                )
                delivery.view = lambda num: {
                    "number": num, "state": "OPEN", "isDraft": False,
                    "baseRefName": "main", "headRefOid": head, "baseRefOid": base,
                }
                pr = {"number": 42, "state": "OPEN", "isDraft": False, "baseRefName": "main", "headRefOid": head, "baseRefOid": base}
                with self.assertRaisesRegex(ValueError, expected_msg) as ctx:
                    delivery.open_droid_review_revision(pr)
                self.assertNotIsInstance(ctx.exception, Pending)

                # Delivery wait path (pending_on_missing=True) must also propagate terminal error, never map to Pending.
                with self.assertRaisesRegex(ValueError, expected_msg) as wait_ctx:
                    delivery.evaluate_review_state(
                        pr, [{"finding_id": "f-1"}], [], kind="implementation", pending_on_missing=True,
                    )
                self.assertNotIsInstance(wait_ctx.exception, Pending)

        # _await_review_evidence requires an explicit pinned 40-char expected_base.
        class MinimalController:
            state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo", "head": head}

        minimal = Delivery(MinimalController(), {"number": 42})
        with self.assertRaises(TypeError):
            minimal._await_review_evidence(42, head, promote=False)
        with self.assertRaisesRegex(ValueError, "pinned expected base SHA"):
            minimal._await_review_evidence(42, head, promote=False, expected_base="not-a-sha")

    def verifies_unpublished_runs_mismatched_base_receipts_and_mid_check_reruns(self):
        from factorylib.forge import ReviewEvidenceMissing, ReviewEvidencePending, completed_review_details
        head = "a" * 40
        base = "b" * 40
        other_base = "c" * 40
        clean_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": base,
            "findings": [],
        })
        mismatched_base_state = json.dumps({
            "head": head, "securityReviewedHead": head, "securityReviewedBase": other_base,
            "findings": [],
        })
        clean_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=990 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {clean_state} -->\n"
                "Security review: no findings.\n"
            ),
        }
        mismatched_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=991 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {mismatched_base_state} -->\n"
                "Security review: no findings.\n"
            ),
        }

        # 1. Unpublished queued/in_progress replacement workflow run overrides older clean summary.
        class DiscoveryForge:
            def __init__(self, listed_runs, total_count=None):
                self.listed_runs = listed_runs
                self.total_count = len(listed_runs) if total_count is None else total_count

            def api(self, endpoint):
                if endpoint == "actions/runs/990":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == "actions/runs/990/attempts/1/jobs?per_page=100":
                    return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                        {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                        {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                    ]}]}
                if endpoint == f"actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100":
                    return {"total_count": self.total_count, "workflow_runs": self.listed_runs}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        unpublished_pending = {
            "id": 995, "status": "queued", "conclusion": None,
            "event": "pull_request", "head_sha": head,
            "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
            "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
        }
        with self.assertRaises(ReviewEvidencePending):
            completed_review_details(
                DiscoveryForge([unpublished_pending]), [clean_comment], head, 42, "main", base,
                require_resolved=False,
            )

        unpublished_failed = dict(unpublished_pending, status="completed", conclusion="failure")
        with self.assertRaisesRegex(ValueError, "failed verification") as fail_ctx:
            completed_review_details(
                DiscoveryForge([unpublished_failed]), [clean_comment], head, 42, "main", base,
                require_resolved=False,
            )
        self.assertNotIsInstance(fail_ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        with self.assertRaisesRegex(ValueError, "exceeds its bound"):
            completed_review_details(
                DiscoveryForge([unpublished_pending], total_count=5), [clean_comment], head, 42, "main", base,
                require_resolved=False,
            )

        # 2. Current-base run carrying a conflicting securityReviewedBase receipt fails verification.
        class MismatchedReceiptForge:
            def api(self, endpoint):
                if endpoint == "actions/runs/991":
                    return {
                        "status": "completed", "conclusion": "success",
                        "event": "pull_request", "head_sha": head,
                        "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                        "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                    }
                if endpoint == f"actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100":
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(f"unexpected endpoint: {endpoint}")

            def file(self, path, ref="main"):
                return "same-workflow"

        for allow_stale in (False, True):
            with self.subTest(allow_stale=allow_stale):
                with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                    completed_review_details(
                        MismatchedReceiptForge(), [mismatched_comment], head, 42, "main", base,
                        require_resolved=False, allow_stale_base=allow_stale,
                        is_trusted_ancestor=(lambda _a, _b: True) if allow_stale else None,
                    )
                self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

        # 3. Rerun starting between attempt-scoped jobs read and run re-read is classified cleanly.
        for rerun_status, rerun_conclusion, expect_pending in (
            ("in_progress", None, True),
            ("completed", "failure", False),
        ):
            with self.subTest(rerun_status=rerun_status, rerun_conclusion=rerun_conclusion):
                reads = {"run": 0}

                class RerunRaceForge:
                    def api(self, endpoint):
                        if endpoint == "actions/runs/990":
                            reads["run"] += 1
                            if reads["run"] == 1:
                                return {
                                    "status": "completed", "conclusion": "success",
                                    "event": "pull_request", "head_sha": head,
                                    "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                    "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                                }
                            return {
                                "status": rerun_status, "conclusion": rerun_conclusion,
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 2,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": base}}],
                            }
                        if endpoint == "actions/runs/990/attempts/1/jobs?per_page=100":
                            return {"jobs": [{"status": "completed", "conclusion": "success", "steps": [
                                {"name": "Verify the pinned review environment", "status": "completed", "conclusion": "success"},
                                {"name": "Run Droid Auto Review", "status": "completed", "conclusion": "success"},
                            ]}]}
                        if endpoint == f"actions/workflows/droid-review.yml/runs?head_sha={head}&event=pull_request&per_page=100":
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                if expect_pending:
                    with self.assertRaises(ReviewEvidencePending):
                        completed_review_details(
                            RerunRaceForge(), [clean_comment], head, 42, "main", base,
                            require_resolved=False,
                        )
                else:
                    with self.assertRaisesRegex(ValueError, "failed verification") as ctx:
                        completed_review_details(
                            RerunRaceForge(), [clean_comment], head, 42, "main", base,
                            require_resolved=False,
                        )
                    self.assertNotIsInstance(ctx.exception, (ReviewEvidenceMissing, ReviewEvidencePending))

    def enforces_final_prepush_fallback_veto_and_propagates_stale_base_errors(self):
        from factorylib.delivery import Delivery
        head = "a" * 40
        other_head = "d" * 40
        base = "b" * 40
        old_base = "c" * 40

        # 1. Late veto arriving during the second completed_review_details lookup in the
        # pre-push fallback branch is caught by the final live PR refresh.
        for veto, expected_err in (
            ("human-thread", "review threads are unresolved"),
            ("changes-requested", "PR has requested changes"),
            ("new-bot-thread", "review threads are unresolved"),
            ("head-drift", "PR target, head, or draft state changed"),
        ):
            with self.subTest(veto=veto):
                comment_reads = {"count": 0}

                class FallbackVetoForge:
                    def api(self, endpoint):
                        if endpoint == "issues/42/comments?per_page=100":
                            comment_reads["count"] += 1
                            return []
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                class StubController:
                    forge = FallbackVetoForge()
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

                delivery = Delivery(StubController(), {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN"}]

                def read_threads(_num):
                    if comment_reads["count"] >= 2:
                        if veto == "human-thread":
                            return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [{"id": "PRRT_late"}])
                        if veto == "changes-requested":
                            return (head, {"reviewDecision": "CHANGES_REQUESTED"}, [{"finding_id": "f-1"}], [])
                        if veto == "new-bot-thread":
                            return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}, {"finding_id": "f-new"}], [])
                    return (head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [])

                def view_pr(num):
                    return {
                        "number": num, "state": "OPEN", "isDraft": False, "baseRefName": "main",
                        "headRefOid": other_head if (comment_reads["count"] >= 2 and veto == "head-drift") else head,
                        "baseRefOid": base,
                    }

                delivery.read_pr_threads = read_threads
                delivery.view = view_pr
                with self.assertRaisesRegex(ValueError, expected_err):
                    delivery.ensure_no_blocking_pr_review_state(
                        expected_head=head,
                        pre_push_verified_bot_ids=frozenset({"f-1"}),
                    )
                self.assertEqual(comment_reads["count"], 2)

        # 2. Terminal verification / Actions errors during stale-base fallback are never masked.
        stale_broken_comment = {
            "user": {"login": "factory-droid[bot]"},
            "body": (
                "<!-- droid-review-summary:v1 -->\n"
                f"<!-- droid-review-completed:v1 head={head} run=996 attempt=1 -->\n"
                f"<!-- droid-review-state:v1 {json.dumps({'head': head, 'securityReviewedHead': head, 'securityReviewedBase': old_base, 'findings': [{'id': 'f-bad', 'sev': 'P99', 'state': 'open'}]})} -->\n"
                "Security review: 1 finding.\n"
            ),
        }
        for mode, expected_msg in (
            ("terminal-verification", "failed verification"),
            ("actions-error", "Actions API 500 error"),
        ):
            with self.subTest(mode=mode):
                run_calls = {"count": 0}

                class StaleErrorForge:
                    def api(self, endpoint):
                        if endpoint == "issues/42/comments?per_page=100":
                            return [stale_broken_comment]
                        if endpoint == "actions/runs/996":
                            run_calls["count"] += 1
                            if mode == "actions-error" and run_calls["count"] >= 2:
                                raise ValueError("Actions API 500 error")
                            return {
                                "status": "completed", "conclusion": "success",
                                "event": "pull_request", "head_sha": head,
                                "path": ".github/workflows/droid-review.yml", "run_attempt": 1,
                                "pull_requests": [{"number": 42, "base": {"ref": "main", "sha": old_base}}],
                            }
                        if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                            return {"total_count": 0, "workflow_runs": []}
                        raise AssertionError(f"unexpected endpoint: {endpoint}")

                    def file(self, path, ref="main"):
                        return "same-workflow"

                class StaleController:
                    forge = StaleErrorForge()
                    git_binary = "git"
                    checkout = self.tree
                    state = {"branch": "feat/issue-42-demo", "work_item": "WI-042", "slug": "demo"}

                    def clean_env(self):
                        return {}

                    def git(self, *args):
                        return ""

                    def execute(self, cmd, **_kw):
                        return (0, "")

                delivery = Delivery(StaleController(), {"number": 42})
                delivery.prs = lambda _b: [{"number": 42, "state": "OPEN"}]
                delivery.read_pr_threads = lambda _n: (
                    head, {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-bad"}], [],
                )
                delivery.view = lambda num: {
                    "number": num, "state": "OPEN", "isDraft": False, "baseRefName": "main",
                    "headRefOid": head, "baseRefOid": base,
                }
                with self.assertRaisesRegex(ValueError, expected_msg):
                    delivery.ensure_no_blocking_pr_review_state(allow_stale_base_bot_threads=True)

    def preserves_draft_promotion_and_rescores_after_main_refresh_without_revision(self):
        from factorylib.delivery import Delivery, RevisionNeeded, StaleBaseDuringReviewWait
        old_base = "b" * 40
        new_base = "c" * 40
        head_1 = "a" * 40
        head_2 = "d" * 40

        # 1. When main moves BEFORE pr ready, StaleBaseDuringReviewWait carries promoted=False,
        # pr ready is not called prematurely, and refresh_stale_base_pr re-verifies draft state
        # before promoting the refreshed PR.
        events = []
        pr_state = {"isDraft": True, "head": head_1, "base": old_base}

        class StubQuality:
            def __init__(self):
                self.score_heads = []

            def gate(self):
                events.append(f"gate:{ctrl.state['head']}")

            def score(self, _issue):
                self.score_heads.append(ctrl.state["head"])
                events.append(f"score:{ctrl.state['head']}")
                if ctrl.state["head"] == head_1:
                    raise RevisionNeeded(["stale-head finding"])

            def handoff(self):
                events.append("handoff")

        class StubForge:
            def api(self, endpoint):
                if endpoint == "issues/42/comments?per_page=100":
                    return []
                if endpoint.startswith("actions/workflows/droid-review.yml/runs?"):
                    return {"total_count": 0, "workflow_runs": []}
                raise AssertionError(endpoint)

            @contextlib.contextmanager
            def bounded(self, _deadline):
                yield

        quality = StubQuality()
        worker_calls = []

        class StubController:
            forge = StubForge()
            git_binary = "git"
            checkout = self.tree
            policy = {"external_wait_seconds": 5, "main_refresh_attempts": 2, "revision_attempts": 2}
            state = {
                "stage": "handoff",
                "branch": "feat/issue-42-demo",
                "work_item": "WI-042",
                "slug": "demo",
                "head": head_1,
                "attempts": {"revision": 0, "main_refresh": 0},
                "evidence": [],
            }

            def clean_env(self):
                return {}

            def git(self, *args):
                if args and args[0] == "ls-remote":
                    return f"{new_base}\trefs/heads/main"
                return ""

            def execute(self, cmd, **_kw):
                return (0, "")

            def quality(self):
                return quality

            def save(self):
                pass

            def publish(self):
                events.append("publish")

            def consume_revision_attempt(self, *, reason=None):
                self.state["attempts"]["revision"] += 1
                events.append(f"consume:{reason}")

            def worker(self, *args, **kwargs):
                worker_calls.append((args, kwargs))
                raise AssertionError("stale-head scorer revision must not launch worker after main refresh")

        ctrl = StubController()
        delivery = Delivery(ctrl, {"number": 42})
        delivery.prs = lambda _b: [{"number": 42, "state": "OPEN", "isDraft": pr_state["isDraft"]}]
        delivery.read_pr_threads = lambda _n: (
            pr_state["head"], {"reviewDecision": "REVIEW_REQUIRED"}, [{"finding_id": "f-1"}], [],
        )
        delivery.view = lambda num: {
            "number": num, "state": "OPEN", "isDraft": pr_state["isDraft"], "baseRefName": "main",
            "headRefOid": pr_state["head"], "baseRefOid": pr_state["base"],
        }

        def fake_apply_refresh(stale_base=None, kind=None, *, checkpoint_stage=None):
            events.append(f"refresh:{stale_base}")
            ctrl.state["head"] = head_2
            pr_state["head"] = head_2
            pr_state["base"] = new_base
            return new_base

        delivery._apply_main_refresh = fake_apply_refresh
        delivery.push = lambda branch, kind=None, *, checkpoint_stage=None: events.append(
            f"push:{ctrl.state['head']}"
        )
        real_await = delivery._await_review_evidence

        def spy_await(pr_num, expected_head, *, promote, expected_base):
            events.append(f"await:promote={promote}:head={expected_head}:base={expected_base}")
            if expected_base == old_base:
                # Exercise real pre-promotion remote_main() check -> StaleBaseDuringReviewWait(promoted=False).
                return real_await(pr_num, expected_head, promote=promote, expected_base=expected_base)
            if promote:
                pr_state["isDraft"] = False
            return frozenset({"f-1"})

        delivery._await_review_evidence = spy_await
        delivery.forge = lambda *args: events.append(f"forge:{args}")

        changed = delivery.quality(branch="feat/issue-42-demo", kind="implementation")
        self.assertTrue(changed)
        self.assertEqual(worker_calls, [])
        self.assertEqual(ctrl.state["attempts"]["revision"], 0)
        self.assertFalse(pr_state["isDraft"])
        self.assertEqual(quality.score_heads, [head_1, head_2])
        self.assertEqual(events, [
            f"gate:{head_1}",
            f"score:{head_1}",
            f"await:promote=True:head={head_1}:base={old_base}",
            f"refresh:{old_base}",
            f"gate:{head_2}",
            f"push:{head_2}",
            f"await:promote=True:head={head_2}:base={new_base}",
            f"gate:{head_2}",
            f"score:{head_2}",
            "publish",
            "handoff",
        ])

        # 2. If a human veto arrives before promotion in refresh_stale_base_pr(promote=True),
        # fail closed without promoting the draft.
        pr_state.update({"isDraft": True, "head": head_1, "base": old_base})
        ctrl.state["head"] = head_1
        promote_calls = []
        delivery._await_review_evidence = lambda *_a, **_kw: promote_calls.append("promoted")
        delivery.read_pr_threads = lambda _n: (
            pr_state["head"], {"reviewDecision": "CHANGES_REQUESTED"}, [{"finding_id": "f-1"}], [],
        )
        with self.assertRaisesRegex(ValueError, "PR has requested changes"):
            delivery.refresh_stale_base_pr("feat/issue-42-demo", 42, old_base, promote=True)
        self.assertEqual(promote_calls, [])
        self.assertTrue(pr_state["isDraft"])

def load_tests(loader, tests, pattern):
    return unittest.TestSuite(FactoryDeliveryTests(name) for name in
                             ("recovers_two_separately_merged_prs_before_closing_the_issue",
                              "recovers_partial_score_transition_before_protected_delivery",
                              "recovers_partial_handoff_transition_before_protected_delivery",
                              "finalizes_only_the_standalone_status_field_and_preserves_crlf",
                              "translates_missing_identity_and_preserves_cancellation_in_identity_env",
                              "rejects_done_when_current_main_fails_strict_spec_validation",
                              "rejects_legacy_merged_implementation_before_metadata_merge",
                              "retries_closeout_after_label_audit_failure_on_closed_issue",
                              "retries_closeout_after_project_audit_failure_on_closed_issue",
                              "ignores_same_named_fork_prs_during_delivery",
                              "rejects_done_on_a_checkout_with_uncommitted_spec_edits",
                              "rejects_skipped_ci_missing_security_and_protection_failure",
                              "cancels_during_external_wait_without_merge_or_completion",
                              "revalidates_new_heads_after_normal_main_integration",
                              "exhausts_main_refresh_budget_without_merging_or_closing",
                              "exhausts_persisted_revision_budget_without_later_worker_launches",
                              "recovers_checkpoint_failure_without_duplicate_delivery",
                              "recovers_comment_failure_without_duplicate_delivery",
                              "recovers_label_failure_without_duplicate_delivery",
                              "recovers_push_failure_without_duplicate_delivery",
                              "resumes_metadata_delivery_without_reimplementation_or_duplicate_prs",
                              "recovers_main_movement_while_review_is_pending",
                              "rejects_retargeting_before_merge_without_merging",
                              "merges_through_an_atomic_main_ref_update",
                              "retarget_race_cannot_merge_into_another_branch",
                              "retries_the_atomic_update_when_main_moves_under_the_push",
                              "rejects_direct_delivery_when_required_pr_approval_is_missing",
                              "rejects_review_evidence_for_non_main_base_after_retarget",
                              "refreshes_when_main_moves_before_atomic_merge_fetch",
                              "refreshes_on_server_side_stale_ref_push_rejection",
                              "rejects_fast_forward_push_when_main_advances_to_branch_ancestor",
                              "rejects_delivery_when_commit_signatures_are_required",
                              "propagates_cancellation_during_merged_readback",
                              "propagates_total_budget_exhaustion_during_merged_readback",
                              "requires_feature_pipeline_tests_for_factory_script_changes",
                              "rejects_metadata_recovery_with_extra_trailing_bytes",
                              "rejects_metadata_recovery_with_a_mode_change",
                              "rejects_ambiguous_work_item_identity_on_main",
                              "rejects_done_when_terminal_pr_ownership_is_ambiguous",
                              "resumes_pushed_implementation_without_relaunching_its_worker",
                              "resumes_pushed_spec_without_relaunching_its_worker",
                              "recovers_the_persisted_revision_reason",
                              "rejects_recovered_merge_whose_head_advanced_after_verification",
                              "rejects_recovered_metadata_merge_whose_head_advanced_after_verification",
                              "recovers_squash_merged_pr_when_implementation_branch_was_deleted",
                              "rejects_closeout_when_another_repository_issue_fails_label_audit",
                              "requires_feature_pipeline_tests_for_unicode_factory_script_paths",
                              "cleans_owned_validation_containers_on_sigterm_in_factory_delivery",
                              "revises_and_delivers_when_handoff_resume_scorers_request_revision",
                              "exhausts_persisted_revision_budget_during_handoff_resume_without_extra_launches",
                              "revises_during_partial_handoff_transition_recovery",
                              "does_not_launch_implementation_worker_when_metadata_scorers_request_revision",
                              "rejects_handoff_revision_that_corrupts_work_item_status_before_commit",
                              "rejects_handoff_revision_that_adds_unquoted_duplicate_status_before_commit",
                              "rejects_partial_handoff_active_change_revision_with_unchecked_tasks_before_commit",
                              "revises_during_partial_handoff_recovery_from_legacy_work_item_marker",
                              "preserves_gate_verified_refresh_head_when_revision_worker_is_interrupted",
                              "rejects_partial_handoff_active_change_revision_with_conflicting_archive_before_commit",
                              "rejects_partial_handoff_active_change_without_spec_admission_before_worker_launch",
                              "resolves_branch_local_work_item_during_legacy_partial_handoff_revision_and_second_resume",
                              "pauses_cleanly_on_quota_during_partial_handoff_revision",
                              "rejects_handoff_revision_that_adds_duplicate_work_item_for_slug_before_commit",
                              "allows_distinct_work_item_slugs_sharing_a_suffix",
                              "rejects_main_refresh_that_introduces_duplicate_work_item_ownership_before_push",
                              "revises_and_delivers_after_droid_review_auto_resolves_bot_threads",
                              "revises_existing_open_pr_with_droid_review_findings_on_resume",
                              "rejects_human_participated_bot_thread_without_revising_or_resolving",
                              "rejects_droid_review_findings_on_metadata_pr_without_launching_worker",
                              "exhausts_revision_budget_when_droid_review_findings_persist",
                              "fails_closed_when_bot_threads_remain_unresolved_after_clean_droid_review",
                              "revises_across_multiple_passes_when_more_than_twelve_findings_remain_open",
                              "revises_open_droid_findings_under_required_approval_and_still_blocks_merge",
                              "rejects_human_thread_on_existing_draft_or_adopted_pr_before_worker_launch",
                              "rejects_human_thread_during_partial_handoff_and_before_repeated_scorer_retry",
                              "rejects_revision_when_unrelated_bot_thread_is_dismissed_or_unknown",
                              "rejects_resume_when_existing_open_pr_has_requested_changes_without_inline_threads",
                              "ignores_large_resolved_review_history_without_hitting_output_limit",
                              "enforces_external_wait_deadline_before_review_revision",
                              "propagates_cancellation_and_budget_exhaustion_during_resume_review_readback",
                              "rejects_dismissed_or_unknown_bot_thread_on_draft_pr_and_partial_handoff_before_launch",
                              "rejects_bot_auto_resolved_thread_with_human_reply_while_allowing_human_resolution",
                              "rejects_maintainer_veto_arriving_during_checkpoint_publication_before_worker_launch",
                              "rejects_ordinary_score_stage_revision_when_existing_pr_has_review_objection",
                              "rejects_thread_resolved_between_list_and_detail_reads_when_human_replied",
                              "rejects_prepush_bot_id_fallback_when_completed_current_head_review_dismisses_finding",
                              "rejects_implement_stage_resume_when_objection_arrives_during_intake",
                              "allows_draft_pr_with_open_bot_thread_after_scorer_revision_to_become_ready_and_await_review",
                              "rejects_review_verification_errors_for_both_prepush_fallback_and_pending_draft_adoption",
                              "rejects_external_head_drift_after_checkpoint_push_before_worker_launch",
                              "rejects_retargeted_implementation_pr_on_resumed_implement_stage_before_worker_launch",
                              "rejects_external_head_drift_after_noop_checkpoint_before_worker_launch",
                              "rejects_blockquote_skip_banner_with_previous_review_history",
                              "waits_through_in_progress_review_run_on_promoted_draft_and_rejects_prepush_fallback",
                              "rejects_human_veto_arriving_during_promoted_draft_review_verification",
                              "verifies_published_review_even_when_bot_threads_are_empty",
                              "rejects_promoted_draft_review_evidence_completed_after_wait_deadline",
                              "rejects_maintainer_veto_arriving_during_completed_review_evidence_lookup",
                              "classifies_active_droid_review_marker_as_pending_and_blocks_prepush_fallback",
                              "skips_droid_review_revision_without_charging_budget_when_findings_cleared_on_same_head",
                              "adopts_ready_pr_with_verified_stale_base_bot_threads_for_main_refresh_without_authorizing_worker",
                              "rejects_resumed_implement_stage_when_pr_head_drifts_during_intake",
                              "parses_top_level_active_markers_and_enforces_session_precedence",
                              "rejects_droid_revision_when_findings_clear_or_pr_closes_during_checkpoint_publication",
                              "rejects_draft_promotion_when_maintainer_veto_arrives_during_evidence_lookup",
                              "enforces_promoted_draft_wait_deadline_transport_timeout_and_main_movement",
                              "refreshes_stale_base_pr_with_bot_findings_before_scorer_revision_and_delivers",
                              "enforces_newer_invalid_review_precedence_reruns_and_explicit_ancestry_verifier",
                              "rejects_scorer_revision_when_open_pr_closes_during_checkpoint_publication",
                              "rechecks_trusted_summary_freshness_in_open_droid_review_revision",
                              "rejects_late_maintainer_veto_arriving_during_final_open_droid_review_verification",
                              "rechecks_review_evidence_after_live_refresh_before_prepush_fallback",
                              "authenticates_incomplete_completions_and_preserves_session_precedence",
                              "recovers_promoted_draft_after_main_movement_in_scorer_and_partial_handoff",
                              "preserves_stale_base_retry_signal_when_main_advances_during_final_review_read",
                              "propagates_terminal_review_verification_and_actions_errors_through_revision_and_wait",
                              "verifies_unpublished_runs_mismatched_base_receipts_and_mid_check_reruns",
                              "enforces_final_prepush_fallback_veto_and_propagates_stale_base_errors",
                              "preserves_draft_promotion_and_rescores_after_main_refresh_without_revision"))
