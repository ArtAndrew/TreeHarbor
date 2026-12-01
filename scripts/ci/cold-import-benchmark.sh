#!/bin/bash
# Run on a disposable GitHub-hosted Linux ARM64 worker after both optimized builds.
set -euo pipefail
umask 077
baseline=$(realpath "$1")
output=$2
candidate=$(git rev-parse --show-toplevel)
test "$(uname -m)" = aarch64
mkdir -m 700 "$output"
root=$(mktemp -d /tmp/th-cold-XXXXXXXX)
build=target/aarch64-unknown-linux-musl/release
helper_dir=$(sudo -n mktemp -d /usr/lib/th-cold-XXXXXXXX)
sudo -n chmod 0755 "$helper_dir"
helper="$helper_dir/treeharbor-cow-driver"
container="th-cold-${root##*-}"
volumes=()
release_volumes() {
    local path
    for path in "${volumes[@]}"; do
        if mountpoint -q "$path"; then sudo -n umount -- "$path" || return 1; fi
    done
    volumes=()
}
cleanup() {
    if docker inspect "$container" >/dev/null 2>&1; then
        docker stop --time 15 "$container" >/dev/null || return 1
        if docker inspect "$container" >/dev/null 2>&1; then docker rm --volumes "$container" >/dev/null || return 1; fi
    fi
    # PostgreSQL may have left these precise socket entries owned by its container user.
    sudo -n rm -f -- "$root/pg/.s.PGSQL.5432" "$root/pg/.s.PGSQL.5432.lock"
    sudo -n rm -f -- "$helper"
    sudo -n rmdir -- "$helper_dir"
    release_volumes || return 1
    if findmnt -rn -o TARGET | awk -v prefix="$root/" 'index($0,prefix)==1 {found=1} END {exit !found}'; then
        echo "Retained measurement directory with an active mount: $root" >&2
        return 1
    fi
    rm -rf -- "$root"
}
trap cleanup EXIT

export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
first=$(python3 "$candidate/scripts/create-preparation-fixture.py" "$root/fixture" --modules 64 --files-per-module 128)
test "$first" = d2784632f690f8e2a226f0f4e084f7bd9f44bcc1
python3 - "$root/fixture" <<'PY'
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1])
tracked = subprocess.check_output(['git', '-C', root, 'ls-files', '-z']).decode().split('\0')
files = [root / name for name in sorted(tracked) if name and not (root / name).is_symlink()
         and (root / name).stat().st_size == 4096][:8]
assert len(files) == 8
for path in files:
    data = path.read_bytes()
    path.write_bytes(bytes([data[0] ^ 255]) + data[1:])
PY
GIT_AUTHOR_NAME='Benchmark Fixture' GIT_COMMITTER_NAME='Benchmark Fixture' \
GIT_AUTHOR_EMAIL='fixture@example.invalid' GIT_COMMITTER_EMAIL='fixture@example.invalid' \
GIT_AUTHOR_DATE='2026-11-10T07:00:00Z' GIT_COMMITTER_DATE='2026-11-10T07:00:00Z' \
    git -C "$root/fixture" -c core.hooksPath=/dev/null commit -qam 'Edit eight files for the revision change fixture'
child=$(git -C "$root/fixture" rev-parse HEAD)
test "$child" = 43c4be83b4145f8d1dee7fbd1b6f195162d5162f
jq -n --arg baseline "$(git -C "$baseline" rev-parse HEAD)" --arg candidate "$(git -C "$candidate" rev-parse HEAD)" \
    --arg baseline_binary "$(sha256sum "$baseline/$build/treeharbor" | cut -d' ' -f1)" \
    --arg candidate_binary "$(sha256sum "$candidate/$build/treeharbor" | cut -d' ' -f1)" \
    --arg kernel "$(uname -srmo)" --argjson cpus "$(nproc)" --arg compiler "$(rustc +1.99.1 -V)" \
    '{baseline:{commit:$baseline,binary_sha256:$baseline_binary},candidate:{commit:$candidate,binary_sha256:$candidate_binary},
      kernel:$kernel,available_cpus:$cpus,compiler:$compiler,
      order:["baseline-1","candidate-1","candidate-2","baseline-2"],os_page_cache:"uncontrolled"}' > "$output/host.json"

# Only the Unix socket is exposed. The benchmark creates a new database schema,
# object store, node, mirror and local pack on each invocation.
mkdir "$root/pg"
chmod 0777 "$root/pg"
docker run --rm --detach --pull=never --network=none --name "$container" \
    -e POSTGRES_USER=treeharbor -e POSTGRES_DB=treeharbor -e POSTGRES_HOST_AUTH_METHOD=trust \
    --mount "type=bind,source=$root/pg,target=/var/run/postgresql" \
    --mount "type=bind,source=$root/pg,target=$root/pg" postgres:18.6 -c listen_addresses= >/dev/null
cat > "$root/psql" <<'SH'
#!/bin/sh
exec /usr/bin/docker exec -i "$TH_BENCH_PG_CONTAINER" /usr/bin/psql "$@"
SH
chmod 0700 "$root/psql"
export TH_BENCH_PG_CONTAINER="$container" TH_BENCH_DIAGNOSTICS=1 TH_BENCH_MEASURE_UPPER=1
url="host=$root/pg user=treeharbor dbname=treeharbor"
printf '%s\n' "$url" > "$root/database.url"
for ((i=0; i<90; i++)); do
    if docker exec "$container" sh -ec 'test "$(cat /proc/1/comm)" = postgres' 2>/dev/null &&
       "$root/psql" --dbname "$url" -Atqc 'SELECT 1' 2>/dev/null | grep -qx 1; then break; fi
    sleep 1
done
test "$i" -lt 90

for label in baseline-1 candidate-1 candidate-2 baseline-2; do
    tree=$candidate
    if [[ $label == baseline-* ]]; then tree=$baseline; fi
    sudo -n install -m 0755 "$tree/$build/treeharbor-cow-driver" "$helper"
    run="$root/$label"
    mkdir -m 0700 "$run" "$run/tmp"
    slots=()
    object_options=()
    if [[ $label == candidate-* ]]; then object_options+=(--group-source-writeback); fi
    for name in slot0 slot1 slot2 slot3 source object-store; do
        path="$run/$name"
        mkdir -m 0700 "$path"
        size=128M
        if [[ $name == object-store ]]; then
            provision_start=$(date +%s%N)
            size=256M
        fi
        truncate -s "$size" "$path.ext4"
        mkfs.ext4 -q -F -m 0 -N 32768 "$path.ext4"
        volumes+=("$path")
        sudo -n mount -o loop,nodev,nosuid "$path.ext4" "$path"
        sudo -n mount --make-private "$path"
        sudo -n chown "$(id -u):$(id -g)" "$path"
        chmod 0700 "$path"
        if [[ $name == slot* ]]; then slots+=(--workspace-volume "$path"); fi
        if [[ $name == object-store ]]; then
            provision_ns=$(( $(date +%s%N) - provision_start ))
            echo "$label service object volume provisioned in $provision_ns ns"
        fi
    done
    mkdir -m 0700 "$run/source/source"
    echo "Measuring $label"
    TMPDIR="$run/tmp" python3 "$candidate/scripts/benchmark-workspace-preparation.py" --packed-git-import \
        --binary "$tree/$build/treeharbor" --psql "$root/psql" --database-url-file "$root/database.url" \
        --repository "$root/fixture" --revision "$first" --next-revision "$child" --output "$output/$label.json" \
        --concurrency 4 --iterations 6 --seed 721 --git-checkout-workers 2 --volume-limit-bytes 134217728 \
        --service-object-volume "$run/object-store" "${object_options[@]}" \
        "${slots[@]}" --cow-shared-node --cow-driver "$helper" --cow-max-images 2 --cow-source-volume "$run/source"
    expected=$(jq -er --arg variant "${label%-*}" '.[$variant].binary_sha256' "$output/host.json")
    jq -e --arg expected "$expected" '.binary_sha256 == $expected' "$output/$label.json" >/dev/null
    writeback=per-file
    if [[ $label == candidate-* ]]; then writeback=volume; fi
    jq -e --arg wb "$writeback" '.service_store == {placement:"dedicated-ext4",writeback:$wb}' "$output/$label.json" >/dev/null
    jq --argjson ns "$provision_ns" '.service_store.provision_ns = $ns' "$output/$label.json" > "$run/saved.json"
    mv "$run/saved.json" "$output/$label.json"
    python3 "$candidate/scripts/ci/summarize-cold-import.py" "$output/$label.json"
    release_volumes
done
python3 "$candidate/scripts/ci/summarize-cold-import.py" \
    "$output/baseline-1.json" "$output/candidate-1.json" "$output/candidate-2.json" "$output/baseline-2.json" \
    | tee "$output/summary.md" >> "$GITHUB_STEP_SUMMARY"
