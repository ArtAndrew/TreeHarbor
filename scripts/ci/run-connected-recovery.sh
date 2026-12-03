#!/bin/bash
set -Eeuo pipefail
umask 077
phase=$1
shift
scripts=$(cd "$(dirname "$0")/.." && pwd)
script="$scripts/check-connected-recovery.py"
network=(--net)
case "$phase" in
    create|upgrade) tool=pg_dump ;;
    restore) tool=pg_restore ;;
    donor) tool=pg_dump; script="$scripts/check-connected-publisher.py" ;;
    rehearse) tool=pg_restore; script="$scripts/check-connected-publisher.py" ;;
    inspect|publish) tool=pg_restore; script="$scripts/check-connected-publisher.py"; network=() ;;
    standalone-donor) tool=pg_dump; script="$scripts/check-standalone-recovery.py" ;;
    standalone-restore) tool=pg_restore; script="$scripts/check-standalone-recovery.py" ;;
    *) exit 2 ;;
esac
root=$(mktemp -d /tmp/thdr-pg.XXXXXXXX)
mkdir "$root/pg"
chmod 0777 "$root/pg"
pg="th-dr-${root##*.}"
cleanup() {
    docker stop --time=5 "$pg" >/dev/null 2>&1 || true
    docker rm -fv "$pg" >/dev/null 2>&1 || true
    sudo -n chown "$(id -u):$(id -g)" "$root/pg"
    rm -rf -- "$root"
}
trap cleanup EXIT
docker run --detach --rm --network none --name "$pg" \
    --mount "type=bind,source=$root/pg,target=/var/run/postgresql" \
    -e POSTGRES_USER=treeharbor_test -e POSTGRES_DB=treeharbor_test \
    -e POSTGRES_HOST_AUTH_METHOD=trust postgres:18.6 -c listen_addresses= -c fsync=on >/dev/null
for ((i=0; i<120; i++)); do
    if docker exec "$pg" sh -ec 'test "$(cat /proc/1/comm)" = postgres && pg_isready -q -U treeharbor_test -d treeharbor_test'; then break; fi
    sleep .25
done
test "$i" -lt 120
printf 'host=%s/pg user=treeharbor_test dbname=treeharbor_test\n' "$root" > "$root/database.url"
tools=("$tool")
if [[ "$phase" == upgrade ]]; then tools+=(pg_restore); fi
for executable in "${tools[@]}"; do
    printf '#!/bin/sh\nexec /usr/bin/docker exec -i -e PGDATABASE -e PGUSER -e PGPASSWORD %s %s "$@"\n' \
        "$pg" "$executable" > "$root/$executable"
    chmod 0700 "$root/$executable"
done
sudo -n unshare "${network[@]}" --uts -- /bin/sh -ec '
    /usr/bin/hostname localhost
    user=$1 pg=$2 scratch=$3
    shift 3
    case "$2" in
        inspect|publish) ;;
        *) test -z "$(/usr/sbin/ip route show)" && test -z "$(/usr/sbin/ip -6 route show default)" || exit 1 ;;
    esac
    case "$2" in
        standalone-donor|standalone-restore)
            exec /usr/sbin/runuser -u "$user" -- /usr/bin/env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=C \
                TH_RUNTIME_PG_CONTAINER="$pg" RUNNER_TEMP="$scratch" /usr/bin/python3 -B "$@" ;;
    esac
    exec /usr/sbin/runuser -u "$user" -- /usr/bin/env -i PATH=/usr/bin:/bin LANG=C /usr/bin/python3 -B "$@"
' driver "$(id -un)" "$pg" "$root" "$script" "$phase" "$@" --database-url-file "$root/database.url" --pg-tool "$root/$tool"
