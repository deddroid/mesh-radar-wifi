#!/bin/sh
# One-time setup of the radar-portal container on Proxmox. Run from your PC:
#
#   ROUTER_IP=192.168.1.1 CT=101 PVE=pve ./deploy/setup.sh
#
# Creates the service user, copies the Home Assistant token, the listener's token and the
# MQTT password (through stdin, never on disk on the Proxmox host) and generates the SSH key the portal uses to read the
# router's DHCP leases. Prints the public key: the router must authorise it.
set -eu
CT=${CT:-101}
PVE=${PVE:-pve}
HA_TOKEN=${HA_TOKEN:-$HOME/.config/ha-token}
ROUTER_IP=${ROUTER_IP:?set ROUTER_IP to the address of your router}

ssh "$PVE" "pct exec $CT -- env ROUTER_IP=$ROUTER_IP sh -s" <<'EOF'
set -eu
id radar-portal >/dev/null 2>&1 || useradd --system --home-dir /var/lib/radar-portal --create-home --shell /usr/sbin/nologin radar-portal
install -d -m 700 -o radar-portal -g radar-portal /var/lib/radar-portal/.ssh
install -d -m 750 -o root -g radar-portal /etc/radar-portal
cat > /var/lib/radar-portal/.ssh/config <<CFG
Host router
  HostName $ROUTER_IP
  User root
  IdentityFile ~/.ssh/id_ed25519
  StrictHostKeyChecking accept-new
CFG
chown radar-portal:radar-portal /var/lib/radar-portal/.ssh/config
[ -f /var/lib/radar-portal/.ssh/id_ed25519 ] || su -s /bin/sh radar-portal -c \
  "ssh-keygen -q -t ed25519 -N '' -C radar-portal@lxc -f /var/lib/radar-portal/.ssh/id_ed25519"
EOF

# Home Assistant is optional: without a token file, remove the two --ha options from
# your unit (the service refuses to start without the file it is told to read).
if [ -s "$HA_TOKEN" ]; then
    ssh "$PVE" "pct exec $CT -- sh -c 'umask 027; cat > /etc/radar-portal/ha-token && chgrp radar-portal /etc/radar-portal/ha-token'" < "$HA_TOKEN"
else
    echo "No Home Assistant token ($HA_TOKEN): remove the --ha options from the unit."
fi

# The listener's token (created by firmware/csi-listener/tools/provision.sh), so the portal
# can show the listener's state and update or restart it. Run this script again after
# provisioning a listener for the first time.
LISTENER_TOKEN=${LISTENER_TOKEN:-$HOME/.config/radar-wifi/listener-token}
if [ -s "$LISTENER_TOKEN" ]; then
    ssh "$PVE" "pct exec $CT -- sh -c 'umask 027; cat > /etc/radar-portal/listener-token && chgrp radar-portal /etc/radar-portal/listener-token'" < "$LISTENER_TOKEN"
else
    # The service refuses to start without the file it is told to read.
    ssh "$PVE" "pct exec $CT -- sh -c 'umask 027; : > /etc/radar-portal/listener-token && chgrp radar-portal /etc/radar-portal/listener-token'"
    echo "No listener token yet ($LISTENER_TOKEN): the Listener view will not be able to act."
fi

# The MQTT password, when the portal sends motion to Home Assistant (--mqtt options).
MQTT_PASSWORD=${MQTT_PASSWORD:-$HOME/.config/radar-wifi/mqtt-password}
if [ -s "$MQTT_PASSWORD" ]; then
    ssh "$PVE" "pct exec $CT -- sh -c 'umask 027; cat > /etc/radar-portal/mqtt-password && chgrp radar-portal /etc/radar-portal/mqtt-password'" < "$MQTT_PASSWORD"
fi

echo "Router key to authorise (read-only, forced command):"
ssh "$PVE" "pct exec $CT -- cat /var/lib/radar-portal/.ssh/id_ed25519.pub"
