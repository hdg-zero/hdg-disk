#!/usr/bin/env bash
# Lance une commande avec de faux disques, sur un bus D-Bus privé : aucun vrai disque n'est touché.
#   scripts/demo-volumes.sh cargo run -p hdg-disk-cli -- volumes
#   scripts/demo-volumes.sh cargo run -p hdg-disk-gui
#   scripts/demo-volumes.sh cargo run -p hdg-disk-cli -- agent
# L'agent affiche de vraies notifications. La commande donnée au démarrage branche une fausse clé ;
# remplacer Plug par Unplug pour l'arracher.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [[ $# -eq 0 ]]; then
    echo "Usage : $0 commande [arguments]" >&2
    exit 2
fi

cargo build --quiet --manifest-path "$root/Cargo.toml" -p hdg-disk-volumes --example fake_udisks
work=$(mktemp -d)
service="" bus=""
cleanup() {
    [[ -z "$service" ]] || kill "$service" 2>/dev/null || true
    [[ -z "$bus" ]] || kill "$bus" 2>/dev/null || true
    rm -rf "$work"
}
trap cleanup EXIT

dbus-daemon --session --nofork --nopidfile --address="unix:path=$work/bus" 2>/dev/null &
bus=$!
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$work/bus"
for _ in {1..50}; do
    [[ -S "$work/bus" ]] && break
    sleep 0.1
done

# La fenêtre des sources, sauf si une autre est demandée.
export HDG_DISK_UI="${HDG_DISK_UI:-$root/ui}"
mkdir "$work/media"
"${CARGO_TARGET_DIR:-$root/target}/debug/examples/fake_udisks" "$work/media" >"$work/log" &
service=$!
for _ in {1..50}; do
    [[ -s "$work/log" ]] && break
    sleep 0.1
done
cat "$work/log" >&2
echo "Brancher une clé : busctl --address=unix:path=$work/bus call org.freedesktop.UDisks2 /demo io.github.hdg_zero.Disk.Demo Plug" >&2

"$@"
