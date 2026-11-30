#!/bin/sh
# Asks GitHub's advisory database about each pinned action in the
# workflows, by the release in its comment (`@<sha> # vX.Y.Z`). Dependabot
# doesn't raise alerts for actions pinned to a commit SHA, so this check
# runs monthly instead (DEV-63). It also checks that each comment's release
# tag points to the pinned commit. Exits non-zero, naming each affected
# action and its advisories. Needs gh and git, with GH_TOKEN set in CI.
#
# Usage: check-advisories.sh [workflow ...]
set -u

# GitHub reads workflows ending in .yml or .yaml; take only files that exist.
if [ "$#" -eq 0 ]; then
	for file in .github/workflows/*.yml .github/workflows/*.yaml; do
		if [ -f "$file" ]; then
			set -- "$@" "$file"
		fi
	done
fi
if [ "$#" -eq 0 ]; then
	echo "check-advisories: no workflows found" >&2
	exit 1
fi
failed=0

# "owner/repo SHA X.Y.Z" for each pinned action, once.
pins=$(sed -nE 's/^[[:space:]-]*uses: ([^@ ]+)@([0-9a-f]{40}) # v?([0-9][0-9.]*)[[:space:]]*$/\1 \2 \3/p' "$@" | sort -u)
if [ -z "$pins" ]; then
	echo "check-advisories: no pinned actions found in $*" >&2
	exit 1
fi

# Any third-party action that isn't pinned with a release comment can't be
# checked; GitHub refuses unpinned ones, so this catches a missing comment.
unchecked=$(grep -hE '^[[:space:]-]*uses: [^.][^@ ]*@' "$@" \
	| grep -vE '@[0-9a-f]{40} # v?[0-9][0-9.]*[[:space:]]*$' || true)
if [ -n "$unchecked" ]; then
	printf 'check-advisories: these actions have no release comment, so they cannot be checked:\n%s\n' "$unchecked" >&2
	failed=1
fi

# Check every pin, even after one is affected, so the report is complete.
# A here-document keeps the loop in this shell, so it can set "failed".
# The commit a release tag points to: for an annotated tag, the peeled
# "^{}" line. Tags are tried with and without a leading "v".
tag_commit() {
	git ls-remote --tags "https://github.com/$1.git" \
		"v$2" "v$2^{}" "$2" "$2^{}" 2>/dev/null \
		| awk '$2 ~ /\^\{\}$/ { peeled = $1 } { any = $1 } END { print (peeled != "" ? peeled : any) }'
}

while read -r action sha version; do
	# The release comment must name the pinned commit, or the advisories
	# below would be checked for the wrong release.
	repo=$(echo "$action" | cut -d/ -f1-2)
	tagged=$(tag_commit "$repo" "$version")
	if [ "$tagged" != "$sha" ]; then
		echo "check-advisories: $action is pinned to $sha, but release $version is ${tagged:-not found}" >&2
		failed=1
		continue
	fi
	if ! found=$(gh api "/advisories?ecosystem=actions&affects=$action@$version" \
		--jq '.[] | "  \(.ghsa_id) (\(.severity)): \(.summary)"'); then
		echo "check-advisories: can't query advisories for $action@$version" >&2
		failed=1
	elif [ -n "$found" ]; then
		printf 'check-advisories: %s %s is affected:\n%s\n' "$action" "$version" "$found" >&2
		failed=1
	else
		echo "check-advisories: $action $version has no advisories"
	fi
done <<PINS
$pins
PINS

exit "$failed"
