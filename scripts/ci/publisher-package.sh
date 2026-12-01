#!/bin/bash
# Install the signed build selected for this provider trial. The recipient also
# verifies the handoff belongs to the donor in this exact workflow attempt.
set -euo pipefail
umask 077
here=$(cd "$(dirname "$0")" && pwd)
case "$(uname -m)" in
    aarch64) binary_sha=46c644f6f5a6fd4b65fb10aa8130aa31166805ec4a29acde887b5f386e00c672 ;;
    x86_64) binary_sha=bb020b35884b2043837ebde48b91266aac7bfbe7b4610dd8eded070c1eef3b31 ;;
    *) exit 2 ;;
esac
bash "$here/install-verified-alpha.sh" v0.1.39-alpha.1 "$RUNNER_TEMP/package"
printf '%s  %s\n' "$binary_sha" "$RUNNER_TEMP/package/bin/treeharbor" | sha256sum --check --strict
if test -n "${ARTIFACT_ID:-}"; then
    [[ "$ARTIFACT_ID" =~ ^[1-9][0-9]*$ && "$BACKUP_SHA256" =~ ^[0-9a-f]{64}$ ]]
    expected="publisher-backup-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
    gh api "repos/$GITHUB_REPOSITORY/actions/artifacts/$ARTIFACT_ID" | jq -e --arg name "$expected" \
        --argjson run "$GITHUB_RUN_ID" '.name==$name and .workflow_run.id==$run and .expired==false and .size_in_bytes<33554432' >/dev/null
    cd "$RUNNER_TEMP"
    gh api "repos/$GITHUB_REPOSITORY/actions/artifacts/$ARTIFACT_ID/zip" > handoff.zip
    unzip -p handoff.zip publisher-backup.tar > publisher-backup.tar
    printf '%s  publisher-backup.tar\n' "$BACKUP_SHA256" | sha256sum --check --strict
    mkdir -m 700 receiver
    python3 -c 'import tarfile; tarfile.open("publisher-backup.tar", "r:").extractall("receiver", filter="data")'
fi
