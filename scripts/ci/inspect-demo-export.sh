#!/bin/bash
# Verify the signed example's public Git export and print its Actions summary.
set -euo pipefail
umask 077
export_dir=$(cd "$1" && pwd)
bundle="$export_dir/history.bundle"
manifest="$export_dir/manifest.json"
review=$(mktemp -d)
trap 'rm -rf -- "$review"' EXIT

git clone --quiet --branch main "$bundle" "$review"
cd "$review"
git bundle verify "$bundle" >&2
git fsck --full --strict >&2
head=$(git rev-parse main)
test "$(git bundle list-heads "$bundle")" = "$head refs/heads/main"
digest=$(sha256sum "$bundle" | cut -d' ' -f1)
jq -e --arg head "$head" --arg digest "$digest" \
    '.refs["refs/heads/main"].git == $head and .bundle_sha256 == $digest' "$manifest" >/dev/null

# Only the synthetic fixture may appear anywhere in the downloadable history.
paths=$(git rev-list main | while read -r commit; do git ls-tree -r --name-only "$commit"; done | sort -u)
test "$paths" = same.txt
check_file() {
    git show "$1:same.txt" | cmp - <(printf '%s\n' "$2")
}
check_file 'main^1^1' base
check_file 'main^1' alpha
check_file main 'alpha + beta'

cat <<'TEXT'
## Two agents edited `same.txt`

The first edit landed. The queue stopped the second edit on a conflict. The scripted agent submitted a resolution, which passed a fresh check and review. After the workspaces were removed, Git recovered these versions from the export.

| Published version | Git commit | Contents of `same.txt` |
| --- | --- | --- |
TEXT
for revision in 'main^1^1' 'main^1' main; do
    printf '| `%s` | `%s` | `%s` |\n' "$revision" \
        "$(git rev-parse --short "$revision")" "$(git show "$revision:same.txt")"
done
cat <<'TEXT'

Download and unzip the artifact below, then run:

```sh
git clone --branch main history.bundle review
git -C review log --oneline --first-parent
git -C review diff 'main^1' main -- same.txt
```
TEXT
