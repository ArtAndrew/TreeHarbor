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
    runs=$(gh api "repos/$repo/actions/workflows/$workflow/runs?branch=$tag&event=workflow_dispatch&status=success&per_page=30")
    read -r run attempt < <(jq -er --arg sha "$source" --arg tag "$tag" --arg repo "$repo" '
      [.workflow_runs[] | select(.head_sha==$sha and .head_branch==$tag and .head_repository.full_name==$repo
         and .path==".github/workflows/release-provenance.yml" and .conclusion=="success")]
      | max_by(.id) | select(.!=null) | [.id,.run_attempt] | @tsv' <<<"$runs")
    [[ "$run" =~ ^[1-9][0-9]*$ && "$attempt" =~ ^[1-9][0-9]*$ ]]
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
