#!/bin/sh
# Builds radar-portal and installs or updates it in a Proxmox container. Run from your PC,
# after deploy/setup.sh has been run once.
#
#   CT=101 PVE=pve ./deploy/install.sh
#
# Installs your own unit and plan drawing when they exist in the repository's local/
# folder (not tracked by Git): local/radar-portal.service and local/plan.png. Without
# them it installs the example unit and the portal shows the example plan.
#
# Safe by construction: the binary is checked against the container's glibc before it is
# copied, and if the service does not come up the previous binary and unit are put back.
set -eu
CT=${CT:-101}
PVE=${PVE:-pve}
BIN=/usr/local/bin/radar-portal
UNIT_PATH=/etc/systemd/system/radar-portal.service
cd "$(dirname "$0")/.."

UNIT=${UNIT:-}
if [ -z "$UNIT" ]; then
    if [ -f ../local/radar-portal.service ]; then UNIT=../local/radar-portal.service; else UNIT=deploy/radar-portal.service; fi
fi
PLAN_IMAGE=${PLAN_IMAGE:-}
if [ -z "$PLAN_IMAGE" ] && [ -f ../local/plan.png ]; then PLAN_IMAGE=../local/plan.png; fi
echo "unit: $UNIT; plan drawing: ${PLAN_IMAGE:-the example compiled in}"

cargo build --release

# The binary is linked on this machine: it must not ask for a newer glibc than the
# container has (seen with log10f wanting GLIBC_2.43 on a Debian 13 that has 2.41).
needs=$(objdump -T target/release/radar-portal | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
has=$(ssh "$PVE" "pct exec $CT -- ldd --version" 2>/dev/null | head -1 | grep -o '[0-9]*\.[0-9]*$')
if [ "$(printf '%s\n%s\n' "$needs" "$has" | sort -V | tail -1)" != "$has" ]; then
    echo "not installed: the binary needs glibc $needs, the container has $has" >&2
    objdump -T target/release/radar-portal | grep "GLIBC_$needs" >&2
    exit 1
fi

scp -q target/release/radar-portal "$PVE:/tmp/radar-portal"
scp -q "$UNIT" "$PVE:/tmp/radar-portal.service"
if [ -n "$PLAN_IMAGE" ]; then
    scp -q "$PLAN_IMAGE" "$PVE:/tmp/radar-portal-plan.png"
    ssh "$PVE" "set -e
pct push $CT /tmp/radar-portal-plan.png /var/lib/radar-portal/plan.png --perms 644
rm /tmp/radar-portal-plan.png
pct exec $CT -- chown radar-portal:radar-portal /var/lib/radar-portal/plan.png"
fi
ssh "$PVE" "set -e
# Copy beside the running binary, then rename: overwriting it in place fails with
# \"Text file busy\" and pct push does not report that as an error.
pct push $CT /tmp/radar-portal $BIN.new --perms 755
pct push $CT /tmp/radar-portal.service $UNIT_PATH.new --perms 644
rm /tmp/radar-portal /tmp/radar-portal.service
pct exec $CT -- sh -c '
    set -e
    [ -f $BIN ] && cp -p $BIN $BIN.prev
    [ -f $UNIT_PATH ] && cp -p $UNIT_PATH $UNIT_PATH.prev
    mv $BIN.new $BIN
    mv $UNIT_PATH.new $UNIT_PATH
    systemctl daemon-reload
    systemctl enable -q radar-portal
    systemctl reset-failed radar-portal
    systemctl restart radar-portal
    sleep 2
    if systemctl is-active -q radar-portal; then
        systemctl --no-pager --lines=3 status radar-portal
    else
        echo \"radar-portal did not start; last log lines:\" >&2
        journalctl -u radar-portal -n 5 --no-pager >&2
        if [ -f $BIN.prev ]; then
            mv $BIN.prev $BIN
            [ -f $UNIT_PATH.prev ] && mv $UNIT_PATH.prev $UNIT_PATH
            systemctl daemon-reload
            systemctl reset-failed radar-portal
            systemctl restart radar-portal
            echo \"previous version restored\" >&2
        fi
        exit 1
    fi
'"
