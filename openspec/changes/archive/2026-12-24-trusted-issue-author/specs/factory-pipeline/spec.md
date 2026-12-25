# Delta Specification: Trusted Issue Author Verification

## ADDED Requirements

### Requirement: Trusted Issue Author Verification
`feature-pipeline.yml` `board-intake` and `scripts/factorylib/controller.py` SHALL require the target issue's `author_association` to be `OWNER`, `MEMBER`, or `COLLABORATOR` before admission or reading title/body. The controller MUST also confirm `admin`, `maintain`, or `write` permission. Outsider associations skip intake (`authorized=false`) and are refused by the controller; API errors or unexpected values fail closed.

#### Scenario: Untrusted issue author is refused before admission or reading body
- GIVEN an open issue whose `author_association` is `NONE`, `FIRST_TIME_CONTRIBUTOR`, `FIRST_TIMER`, `CONTRIBUTOR`, or `MANNEQUIN`
- WHEN `board-intake` or `Controller.stage()` / `Controller.prepare()` evaluates the issue
- THEN `board-intake` emits `authorized=false` without invoking `droid-pipeline`, and the controller raises a refusal error before fetching issue title or body

#### Scenario: API error or unexpected association fails closed
- GIVEN an issue lookup that fails, returns a non-issue or pull request, omits `author_association`, or returns an unrecognized association value
- WHEN `board-intake` or `Controller.stage()` evaluates the issue
- THEN admission fails closed with a non-zero exit or raised error without reading untrusted title/body or mutating repository state

#### Scenario: Trusted repository insider with write access is admitted
- GIVEN an open issue whose `author_association` is `OWNER`, `MEMBER`, or `COLLABORATOR` and (in the controller) whose author holds `admin`, `maintain`, or `write` permission
- WHEN `board-intake` and `Controller.stage()` evaluate the issue
- THEN `board-intake` sets `authorized=true` and the controller proceeds to read issue state and title/body
