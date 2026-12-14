#!/bin/sh
# Builds radar-portal and the collector (csi-view without a window) and installs or
# updates both in a Proxmox container. Run from your PC, after deploy/setup.sh has been
# run once.
#
#   CT=101 PVE=pve ./deploy/install.sh
#
# Installs your own units and plan drawing when they exist in the repository's local/
# folder (not tracked by Git): local/radar-portal.service, local/radar-collector.service
# and local/plan.png. Without them it installs the example units and the portal shows the
# example plan. COLLECTOR=0 installs the portal only.
#
# Safe by construction: each binary is checked against the container's glibc before it is
# copied, and if a service does not come up its previous binary and unit are put back.
set -eu
CT=${CT:-101}
PVE=${PVE:-pve}
COLLECTOR=${COLLECTOR:-1}
cd "$(dirname "$0")/.."

# The unit to install for service $1: local/$1.service when it exists, the example otherwise.
unit_for() {
    if [ -f "../local/$1.service" ]; then echo "../local/$1.service"; else echo "deploy/$1.service"; fi
}

UNIT=${UNIT:-$(unit_for radar-portal)}
PLAN_IMAGE=${PLAN_IMAGE:-}
if [ -z "$PLAN_IMAGE" ] && [ -f ../local/plan.png ]; then PLAN_IMAGE=../local/plan.png; fi
echo "unit: $UNIT; plan drawing: ${PLAN_IMAGE:-the example compiled in}"

cargo build --release
if [ "$COLLECTOR" = 1 ]; then
    # Without the window: no graphics libraries, and a glibc old enough for the container.
    (cd ../csi-view && cargo build --release --no-default-features --bin csi-view --target-dir target/collector)
fi

HAS_GLIBC=$(ssh "$PVE" "pct exec $CT -- ldd --version" 2>/dev/null | head -1 | grep -o '[0-9]*\.[0-9]*$')

# Refuses binary $1 when it asks for a newer glibc than the container has (seen with
# log10f wanting GLIBC_2.43 on a Debian 13 that has 2.41). Weak symbols do not count:
# the binary runs without them.
check_glibc() {
    needs=$(objdump -T "$1" | grep -v ' w ' | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
    if [ "$(printf '%s\n%s\n' "$needs" "$HAS_GLIBC" | sort -V | tail -1)" != "$HAS_GLIBC" ]; then
        echo "not installed: $1 needs glibc $needs, the container has $HAS_GLIBC" >&2
        objdump -T "$1" | grep "GLIBC_$needs" >&2
        exit 1
    fi
}

# Installs binary $2 and unit $3 as service $1, and restarts it; puts the previous ones
# back if it does not come up.
install_service() {
    name=$1
    bin=/usr/local/bin/$(basename "$2")
    unit_path=/etc/systemd/system/$name.service
    scp -q "$2" "$PVE:/tmp/$name.bin"
    scp -q "$3" "$PVE:/tmp/$name.service"
    ssh "$PVE" "set -e
# Copy beside the running binary, then rename: overwriting it in place fails with
# \"Text file busy\" and pct push does not report that as an error.
pct push $CT /tmp/$name.bin $bin.new --perms 755
pct push $CT /tmp/$name.service $unit_path.new --perms 644
rm /tmp/$name.bin /tmp/$name.service
pct exec $CT -- sh -c '
    set -e
    [ -f $bin ] && cp -p $bin $bin.prev
    [ -f $unit_path ] && cp -p $unit_path $unit_path.prev
    mv $bin.new $bin
    mv $unit_path.new $unit_path
    systemctl daemon-reload
    systemctl enable -q $name
    systemctl reset-failed $name
    systemctl restart $name
    sleep 2
    if systemctl is-active -q $name; then
        systemctl --no-pager --lines=3 status $name
    else
        echo \"$name did not start; last log lines:\" >&2
        journalctl -u $name -n 5 --no-pager >&2
        if [ -f $bin.prev ]; then
            mv $bin.prev $bin
            [ -f $unit_path.prev ] && mv $unit_path.prev $unit_path
            systemctl daemon-reload
            systemctl reset-failed $name
            systemctl restart $name
            echo \"previous version restored\" >&2
        fi
        exit 1
    fi
'"
}

check_glibc target/release/radar-portal
COLLECTOR_BIN=../csi-view/target/collector/release/csi-view
if [ "$COLLECTOR" = 1 ]; then check_glibc "$COLLECTOR_BIN"; fi

if [ -n "$PLAN_IMAGE" ]; then
    scp -q "$PLAN_IMAGE" "$PVE:/tmp/radar-portal-plan.png"
    ssh "$PVE" "set -e
pct push $CT /tmp/radar-portal-plan.png /var/lib/radar-portal/plan.png --perms 644
rm /tmp/radar-portal-plan.png
pct exec $CT -- chown radar-portal:radar-portal /var/lib/radar-portal/plan.png"
fi
install_service radar-portal target/release/radar-portal "$UNIT"
if [ "$COLLECTOR" = 1 ]; then
    install_service radar-collector "$COLLECTOR_BIN" "$(unit_for radar-collector)"
fi
