#!/usr/bin/env bash
# Essais de la fenêtre dans un compositeur sans écran, un fichier par processus : chaque essai a son
# bureau, son dossier personnel et ses disques simulés.
#
#   scripts/essais.sh [OPTIONS DE PYTEST]
#
# Demande quickshell, sway, wtype, grim, wlr-protocols, dbus et pytest. Captures dans target/captures.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

cargo build --locked -p hdg-disk-cli -p hdg-disk-gui
cargo build --locked -p hdg-disk-volumes --example fake_udisks
journal=$(mktemp -d)
trap 'rm -rf "$journal"' EXIT

declare -A essais
for fichier in tests/ui/test_*.py; do
    nom=$(basename "$fichier" .py)
    python3 -m pytest -q --tb=short -p no:cacheprovider "$fichier" "$@" >"$journal/$nom" 2>&1 &
    essais[$nom]=$!
done
echec=0
for nom in "${!essais[@]}"; do
    # 5 : aucun essai ne correspond au filtre demandé.
    wait "${essais[$nom]}" || [[ $? -eq 5 ]] || echec=1
    cat "$journal/$nom"
done
exit "$echec"
