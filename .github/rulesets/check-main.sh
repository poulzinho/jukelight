#!/bin/sh
# Checks that the ruleset protecting main matches CI and the decisions in
# DEV-62: the required checks are exactly the jobs in ci.yml, and each rule
# is present. Exits non-zero, naming what differs.
#
# Usage: check-main.sh [ruleset.json] [ci.yml]
set -u

ruleset=${1:-.github/rulesets/main.json}
workflow=${2:-.github/workflows/ci.yml}
failed=0

fail() {
	printf 'check-main: %s\n' "$1" >&2
	failed=1
}

# The jobs' names: "name:" lines indented by four spaces, under "jobs:".
jobs=$(sed -n '/^jobs:/,$ s/^    name: //p' "$workflow" | sort)
checks=$(jq -r '.rules[] | select(.type == "required_status_checks")
	| .parameters.required_status_checks[].context' "$ruleset" | sort)

if [ -z "$jobs" ]; then
	fail "no job names found in $workflow"
fi

# Every job needs a name: a job without one reports a check named after its
# key, which the ruleset wouldn't require. Jobs are keys indented by two
# spaces under "jobs:", perhaps with a comment; their settings are
# indented by four.
unnamed=$(awk '
	/^jobs:/ { in_jobs = 1; next }
	in_jobs && /^[^ #]/ { in_jobs = 0 }
	in_jobs && /^  [A-Za-z0-9_-]+:[ ]*(#.*)?$/ {
		if (job != "" && !named) print job
		job = $1; sub(/:$/, "", job); named = 0; next
	}
	in_jobs && /^    name: / { named = 1 }
	END { if (job != "" && !named) print job }
' "$workflow")
if [ -n "$unnamed" ]; then
	fail "every job in $workflow needs a name; without one: $(printf "%s " "$unnamed" | tr "\n" " ")"
fi
if [ "$jobs" != "$checks" ]; then
	fail "required checks differ from the jobs in $workflow"
	printf 'jobs:\n%s\nrequired checks:\n%s\n' "$jobs" "$checks" >&2
fi

# Each rule from the design, as a jq test on the ruleset.
expect() {
	if [ "$(jq "$2" "$ruleset")" != "true" ]; then
		fail "$1"
	fi
}

expect "it must apply to the default branch, and be active" \
	'.target == "branch" and .enforcement == "active"
	and .conditions.ref_name.include == ["~DEFAULT_BRANCH"]'
expect "it must exclude no branch, or main could be left out" \
	'(.conditions.ref_name.exclude // []) == []'
expect "changes must go through a pull request, with no approvals required" \
	'any(.rules[]; .type == "pull_request"
	and .parameters.required_approving_review_count == 0)'
expect "squash must be the only merge method" \
	'any(.rules[]; .type == "pull_request"
	and .parameters.allowed_merge_methods == ["squash"])'
expect "required checks must not be strict" \
	'any(.rules[]; .type == "required_status_checks"
	and .parameters.strict_required_status_checks_policy == false)'
expect "every required check must come from GitHub Actions" \
	'[.rules[] | select(.type == "required_status_checks")
	| .parameters.required_status_checks[].integration_id]
	| length > 0 and all(. == 15368)'
expect "linear history, no force pushes and no deletion must be required" \
	'[.rules[].type] | contains(["required_linear_history",
	"non_fast_forward", "deletion"])'
expect "admins may bypass only through a pull request" \
	'.bypass_actors == [{"actor_id": 5, "actor_type": "RepositoryRole",
	"bypass_mode": "pull_request"}]'

if [ "$failed" -eq 0 ]; then
	echo "check-main: the ruleset matches CI and the design"
fi
exit "$failed"
