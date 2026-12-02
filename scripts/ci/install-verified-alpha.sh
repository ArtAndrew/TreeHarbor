#!/bin/bash
# Install an official release or the signed archive awaiting publication.
set -euo pipefail
tag=$1
prefix=$2
repo=ArtAndrew/TreeHarbor
workflow=release-provenance.yml
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+-alpha\.[0-9]+$ && "$prefix" == /* && ! -e "$prefix" ]]
arch=$(uname -m)
[[ "$arch" = x86_64 || "$arch" = aarch64 ]]
source=$(gh api "repos/$repo/git/ref/tags/$tag" --jq '.object | select(.type=="commit") | .sha')
[[ "$source" =~ ^[0-9a-f]{40}$ ]]
stem="treeharbor-${tag#v}-$arch-unknown-linux-musl"
downloads="$prefix-artifacts"
mkdir -m 700 "$downloads"
if test "$(gh release view "$tag" --repo "$repo" --json isDraft --jq .isDraft 2>/dev/null || true)" = false; then
    gh release download "$tag" --repo "$repo" --dir "$downloads" \
        -p "$stem.tar.gz" -p "$stem.tar.gz.sha256" -p "$stem.provenance.sigstore.json"
else
    actions_api() { gh api -H 'X-GitHub-Api-Version: 2026-03-10' "$1"; }
    signed_run() {
        jq -r --arg sha "$source" --arg tag "$tag" --arg repo "$repo" --arg path ".github/workflows/$workflow" '
          (.workflow_runs // [.]) | map(select(.head_sha==$sha and .head_branch==$tag and .event=="workflow_dispatch"
            and .path==$path and .status=="completed" and .conclusion=="success"
            and .repository.full_name==$repo and .head_repository.full_name==$repo
            and .repository.id>0 and .head_repository.id==.repository.id))
          | max_by(.id) | select(.!=null) | [.id,.run_attempt] | @tsv'
    }
    listing="repos/$repo/actions/workflows/$workflow/runs"
    selected=$(actions_api "$listing?branch=$tag&event=workflow_dispatch&status=success&per_page=30" | signed_run)
    # The filtered index can also return an older success for the same tag.
    # Compare the newest visible match from the workflow's unfiltered history.
    for query in 'per_page=100' 'per_page=100&page=2' 'per_page=100&page=3'; do
        page=$(actions_api "$listing?$query")
        recent=$(signed_run <<<"$page")
        if [[ -n "$recent" ]]; then
            read -r recent_id _ <<<"$recent"
            read -r filtered_id _ <<<"$selected"
            if (( recent_id > ${filtered_id:-0} )); then selected=$recent; fi
            break
        fi
        if jq -e '(.workflow_runs | length) < 100' <<<"$page" >/dev/null; then break; fi
    done
    [[ -n "$selected" ]] || { printf 'No successful signing run found for %s at %s\n' "$tag" "$source" >&2; exit 1; }
    read -r run attempt <<<"$selected"
    [[ "$run" =~ ^[1-9][0-9]*$ && "$attempt" =~ ^[1-9][0-9]*$ ]]
    test "$(actions_api "repos/$repo/actions/runs/$run" | signed_run)" = "$selected"
    gh run download "$run" --repo "$repo" --dir "$downloads" \
        --name "treeharbor-alpha-signed-$run-$attempt-$arch-$source"
fi
cd "$downloads"
gh attestation verify "$stem.tar.gz" --bundle "$stem.provenance.sigstore.json" --repo "$repo" \
    --signer-workflow "$repo/.github/workflows/$workflow" --signer-digest "$source" \
    --source-digest "$source" --source-ref "refs/tags/$tag" --deny-self-hosted-runners
sha256sum --check --strict "$stem.tar.gz.sha256"
tar -xzf "$stem.tar.gz"
sh "$stem/install.sh" --prefix "$prefix"
test "$("$prefix/bin/treeharbor" --version)" = "treeharbor ${tag#v}"
