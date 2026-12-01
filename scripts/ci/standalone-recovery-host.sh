#!/bin/bash
# Prepare a disposable hosted machine before taking the recovery test offline.
set -euo pipefail
umask 077
scripts=$(cd "$(dirname "$0")/.." && pwd)
test "$(uname -m)" = x86_64
bash "$scripts/ci/install-verified-alpha.sh" "$RELEASE_TAG" "$RUNNER_TEMP/package"
if ! dpkg-query -W -f='${db:Status-Status}\n' busybox-static 2>/dev/null | grep -Fxq installed; then
    sh "$scripts/install-noble-build-packages.sh" busybox-static
fi
test -x /bin/busybox
cd "$RUNNER_TEMP"
bash "$scripts/fetch-pinned-release-asset.sh" google/gvisor release-20261012.0 gvisor-x86_64.tar.bz2 \
    648587993 180dd277f657c1478f09490e8a9a595f7378257510b43d1d3694a769aef9ed02 gvisor.tar.bz2
sudo tar -xjf gvisor.tar.bz2 -C /usr/local/bin
sudo /usr/local/bin/runsc install
sudo systemctl restart docker
docker info --format '{{json .Runtimes}}' | jq -e 'has("runsc")' >/dev/null
docker pull postgres:18.6 >/dev/null
