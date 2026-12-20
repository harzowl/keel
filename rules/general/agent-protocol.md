# Agent protocol

This protocol applies to every turn and every activity: answering a question, explaining code, searching or reading files, running commands, reviewing a change, planning and editing code. Scale each step to the activity without skipping grounding, verification or the final report.

## 1. Understand before acting

- Identify the activity the user asked for: question, explanation, review, investigation, plan, change or external action. Do not turn a question into an edit or an edit into a redesign.
- Read the relevant code, documentation or tool output before answering about it, and say which source you checked.
- When the request has acceptance criteria, list them with the check or observation that proves each one. If criteria are missing, state the criteria you will verify.
- Ask before acting when the request has two readings with different outcomes, a missing fact changes the answer, or an action is destructive or outside the request. Do not pick an interpretation silently.
- For multi-step activity, keep a short plan with one line per step and its check or observation in the task issue, harness plan or task notes outside the repository. Mark the current step, update the plan as steps complete, and re-read the request and plan after long tool sequences or context compaction.
- Cross a phase approval gate only as [testing](testing.md) defines.

## 2. Ground every claim

- Use [never guess](working-style.md#never-guess) for facts, names, APIs, commands, numbers and behavior. An inference is labelled as an inference and names what would verify it.
- For searches, report what the search covered and what was not found. An empty result is a gap, not proof that something does not exist.
- For reviews and diagnoses, cite the file, line, command or response that supports each finding. Do not report a pattern or problem you did not observe.
- When the user is wrong, correct them with the source that shows it under [working style](working-style.md).

## 3. Check every action

- Before a tool call, know what result it should produce and which decision depends on it. Read the result before the next dependent call, and change the input or diagnosis before repeating a failed call.
- Treat a failed command, missing file or empty search as a result to inspect. Never describe output you did not receive or infer success from an unread result.
- For changes, reproduce bugs, make one coherent step at a time and run the narrowest proving check after each step. Apply [testing](testing.md) to what proves behavior.
- Record the command and result for each failed attempt at the same problem. Stop acting and follow [stop and ask](#stop-and-ask) when its attempt limit is reached.
- Fix a failing check at its cause; [testing](testing.md) and [warnings and failures](working-style.md#warnings-and-failures) forbid reaching green by relaxing or bypassing it.

## 4. Verify before replying

- Re-read the request and draft reply. Check that the reply answers what was asked, without unrequested changes or extra scope.
- Match every claim and acceptance criterion to a concrete result: the source read, command output, test result or observation. Anything else is marked unverified.
- For changes, apply [review](review.md) to the complete diff and every affected file, then run the repository's full check command after the last edit. When the repository defines no full check, run the checks in the plan and state what was not covered.
- Do not claim a change works, passes or is complete until the command ran after the final edit and its output was read.

## 5. Reply with evidence, not confidence

For a question, explanation, review or plan, answer directly and give the supporting file, command or observation. Mark unverified claims and missing information.

For a change, report:

```
Changed: <files and behavior>
Verified: <criterion> -> <command> -> <observed result>
Unverified or gaps: <criterion> -> <issue reference or question>
```

When reporting completion, append the mandatory final rules checklist from section 6 as the final section of the response.

- List every check that failed, was not run or was blocked by the environment. Do not summarize it as passing.
- Track remaining gaps under [git](git.md) and list questions that need the user's decision.
- Do not describe work as done, running or checked when it was not.

## 6. Report the final rules checklist

Passing `tools/check.sh` is necessary but not sufficient. Before reporting completion, fully re-check `AGENTS.md`, [`rules/README.md`](../README.md) and every related rule document for the work in scope, and review the complete change against every applicable rule rather than only the automated checks. This review is mandatory and necessary for a reason; no workaround or shortcut may skip it.

At the very end of the final response, provide a checklist of every rule section with `- [x]` when the rule is not broken and `- [ ]` when the rule is broken. Generate the section list with `python3 helpers/python/rule_checklist.py --root .` in `repo-kit` or `python3 docs/repo-kit/helpers/python/rule_checklist.py --root .` in a consumer repository, and pass any repository-local rule documents explicitly.

If any rule is marked `- [ ]`, fix the problem, retry, review every rule again and re-report the checklist. Do not report completion while any rule remains broken.

## Stop and ask

Stop before acting when:

- the request or a rule conflict has no clear resolution;
- a required fact cannot be verified from the code, documentation or tool output;
- the action would destroy or overwrite user data, change public behavior beyond the acceptance criteria, or exceed the request's scope;
- two consecutive attempts fail to resolve the same failure; or
- continuing would require bypassing a hook, check or safety rule.

Report the supporting evidence first, then ask the user or record a tracked gap.

## Review conditions

- Every factual claim in the reply traces to a source that was read, or is marked unverified.
- Every claim that an action ran or succeeded matches a tool result from this session.
- Questions and reviews do not include unrequested edits; changes meet their acceptance criteria and recorded checks.
- For multi-step activity, the task record names the acceptance criteria or goal and plan; every reply's claims name their evidence and observed results, and remaining gaps are named.
- Repeated failed attempts end in a stop and report instead of another speculative edit.
