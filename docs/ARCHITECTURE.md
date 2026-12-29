# Architecture de hdg-disk

**hdg-disk** est un gestionnaire de stockage natif en Rust conçu pour Arch Linux, qui combine un parcours disque parallèle (`getdents64` + `statx`), une attribution par programme en 5 couches, un index persistant (`zstd` + `redb`), la gestion des volumes par UDisks2, une fenêtre Qt Quick affichée par Quickshell et un helper privilégié isolé via D-Bus et Polkit.

## Vue d'ensemble et frontière de privilèges

```mermaid
flowchart LR
    subgraph User["Espace utilisateur (sans privilèges root)"]
        CLI["hdg-disk-cli (hdg-disk)"]
        GUI["hdg-disk-gui (pont)"]
        UI["ui/ (fenêtre Quickshell)"]
        UI <-- "JSON par lignes" --> GUI
        CORE["hdg-disk-core (scanner statx, arbre arène)"]
        SRC["hdg-disk-sources (pacman, 15 détecteurs, 5 couches, cleanup)"]
        IDX["hdg-disk-index (snapshots zstd, historique redb)"]
        VOL["hdg-disk-volumes (client UDisks2)"]
        CLI --> CORE
        CLI --> SRC
        CLI --> IDX
        AGENT["hdg-disk-agent (montage automatique)"]
        CLI --> VOL
        CLI --> AGENT
        AGENT --> VOL
        GUI --> CORE
        GUI --> SRC
        GUI --> IDX
        GUI --> VOL
    end

    subgraph System["Service du système (root)"]
        UDISKS["UDisks2"]
    end

    subgraph Root["Helper privilégié restreint"]
        HELPER["hdg-disk-helper (root)"]
        POLKIT["Polkit (auth_admin_keep)"]
        FAN["fanotify (optionnel)"]
        HELPER --> POLKIT
        HELPER --> FAN
    end

    VOL -- "D-Bus org.freedesktop.UDisks2" --> UDISKS
    UDISKS --> POLKIT

    CLI -- "D-Bus io.github.hdg_zero.Disk" --> HELPER
    GUI -- "D-Bus io.github.hdg_zero.Disk" --> HELPER
    HELPER -- "Créateurs observés, filtrés par UID" --> CLI & GUI
```

Dans ce projet, seul `hdg-disk-helper` tourne avec privilèges root (activable à la demande via D-Bus). L'interface graphique et l'analyseur restent entièrement dans l'espace utilisateur.

## Découpage en crates

| Crate | Rôle | Privilèges |
| --- | --- | --- |
| `hdg-disk-core` | Scanner `statx` + `getdents64` (`crossbeam-deque`), repli `jwalk`, `io_uring` optionnel, arbre compact, `mountinfo`, diff, export `ncdu`, `/proc/*/fd` | Utilisateur |
| `hdg-disk-sources` | Base locale pacman (`/var/lib/pacman/local`), 15 détecteurs Arch + `open_deleted`, marqueurs de projet, résolution XDG, attribution 5 couches, `cgroups v2` / `/proc/<pid>/io`, catalogue de nettoyage sûr | Utilisateur |
| `hdg-disk-index` | Instantanés `postcard` + `zstd` (< 300 ms au démarrage), base transactionnelle `redb` (historique scans, répertoires, propriétaires) | Utilisateur |
| `hdg-disk-volumes` | Client UDisks2 : disques, volumes, montage, LUKS, éjection, santé SMART et NVMe, surveillance par signaux | Utilisateur |
| `hdg-disk-agent` | Agent de session : décision, notifications, verrouillage, réglages. Bibliothèque appelée par `hdg-disk agent` | Utilisateur |
| `hdg-disk-helper` | Service D-Bus `zbus` (`io.github.hdg_zero.Disk`) protégé par Polkit avec liste blanche fermée d'actions + démon `fanotify` optionnel | Root restreint |
| `hdg-disk-cli` | Binaire `hdg-disk` (`ui`, `scan`, `sources`, `programs`, `growth`, `live`, `clean`, `open-deleted`, `volumes`, `mount`, `unmount`, `unlock`, `lock`, `eject`, `agent`, `health`, `refresh-pacman-index`) | Utilisateur |
| `hdg-disk-gui` | Binaire `hdg-disk-gui` : ouvre la fenêtre de `ui/`, garde l'état des six vues et exécute ce qui est confirmé | Utilisateur |

## Modèle mémoire de l'arbre (`ScanTree`)

- `nodes: Vec<Node>` avec indices `NodeId(u32)` (`<= 56` octets par nœud).
- `names: Vec<u8>` : arène d'octets contiguë évitant des millions de `String` sur le tas.
- Invariant structurel `parent < child` : permet l'agrégation ascendante en une seule passe inverse.
- Déduplication des liens durs via une table sharded `(dev, ino)` interrogée uniquement lorsque `stx_nlink > 1`.
- Un scan annulé rend une erreur, jamais un arbre partiel. La GUI garde alors les résultats précédents.
- L'export `ncdu` est écrit au fil du parcours, sans construire de JSON en mémoire. Chaque entrée porte sa taille propre, que `ncdu` additionne.
- Un point de montage est décrit par le dernier système monté dessus. Un point `autofs` en attente n'est pas déclenché (`AT_NO_AUTOMOUNT`).
- Mesure systématique de la taille allouée (`stx_blocks * 512`) à côté de la taille apparente (`stx_size`), essentielle pour les fichiers creux (`qcow2`, swapfiles).

## Attribution par programme en 5 couches

| Couche | Mécanisme | Confiance |
| --- | --- | --- |
| 1. Paquets | Lecture directe de `/var/lib/pacman/local/*/{desc,files}` | Certaine |
| 2. Sources connues | 15 détecteurs Arch (cargo, pacman, AUR, journald, coredump, Docker, Podman, Flatpak, snapper/qgroups, VM, navigateurs, corbeille…) | Certaine |
| 3. Marqueurs projet | `CACHEDIR.TAG`, `Cargo.toml`, `package.json`, `.git`, `pyproject.toml`, `go.mod`, `project.godot`, `CMakeLists.txt` | Forte |
| 4. Chemins XDG | `~/.cache/<x>`, `~/.config/<x>`, `~/.local/share/<x>`, `~/.var/app/<id>` via table d'alias + `.desktop` + `/usr/bin` | Moyenne |
| 5. Observation | Démon `fanotify` (`FAN_REPORT_DFID_NAME`) enregistrant le processus/paquet créateur dans `/var/lib/hdg-disk/observed.zst` | Observée |

Les marqueurs sont cherchés parmi les noms déjà présents dans l'arbre, sans nouvel accès au disque, et ignorés à l'intérieur d'une source connue : les paquets de `node_modules` ne sont pas des projets.

`analyze_tree` enchaîne détection et attribution, et `IndexPaths::save_scan` enregistre l'ensemble : la CLI et la GUI partagent ces deux fonctions.

L'agrégation par propriétaire additionne uniquement la taille propre de chaque nœud (`node.allocated_bytes - sum(children.allocated_bytes)`), garantissant que la somme des propriétaires + orphelins égale exactement le total du scan sans double comptage.

## Sécurité et nettoyage sûr

Le module `hdg-disk-sources::cleanup` est découpé par responsabilité :

| Fichier | Rôle |
| --- | --- |
| `catalog.rs` | Liste fermée des actions et leurs propriétés (`requires_root`, `takes_path`, sûreté) |
| `plan.rs` | `ActionPlan` : opération typée, construite une fois par demande, affichée par `simulate_action` et lancée par `execute_action` |
| `protect.rs` | Chemins protégés et programmes ouverts |
| `trash.rs` | Corbeille FreeDesktop |
| `audit.rs` | Journal JSONL des exécutions |

- Aucun appel shell libre ni chemin libre dans `hdg-disk-helper` : API D-Bus fermée aux seules 6 actions système (`PaccacheKeep2`, `JournalVacuum`, `CoredumpClean`, `DockerPrune`, `PacmanOrphansRemove`, `SnapperDeleteOld`), authentification Polkit sur `SimulateAction`, `ExecuteAction`, `GetRootSourceStats` et `GetRecentFanotifyEvents`, et accès D-Bus limité à `root` et au groupe `wheel`.
- Garde `is_protected_path` refusant tout chemin relatif ou contenant `.` / `..`, sans jamais canonicaliser le dernier composant (un lien symbolique vers un projet n'expose jamais sa cible). Les zones protégées (`/usr`, `/etc`, `/opt`, `/boot`, `/root`, `/var/lib`, `/.snapshots`, `/timeshift-btrfs`, dossier personnel et ses secrets, `/home` d'autrui, fichiers d'un paquet pacman) sont comparées dans les deux sens : un chemin à l'intérieur d'une zone est refusé, un ancêtre qui la contient aussi. La garde ne s'applique qu'aux actions qui reçoivent un chemin.
- Un seul processus `hdg-disk-helper` configuré par `/etc/hdg-disk/helper.conf` (`HDG_DISK_FANOTIFY=1`), écrivant son état dans `/var/lib/hdg-disk/`. `pacman-db.zst` est public ; `observed.zst` et `actions.log` sont réservés à root (`0600`). `GetObservedCreators` filtre les créateurs selon l'UID donné par le bus : l'appelant voit ses fichiers et ceux de root hors de `/home`. Un auteur non identifié (`UNKNOWN_UID`) n'est montré qu'à root.
- Le helper traite ses travaux longs hors des fils qui servent le bus. Les créateurs observés sont écrits toutes les 60 s et à l'arrêt. Si la surveillance s'interrompt, `FanotifyStatus` la dit inactive.
- L'unité systemd n'active pas `ProtectKernelModules`, qui masquerait `/usr/lib/modules` aux hooks de `pacman -Rns`.
- Secours `pkexec` limité au binaire installé `/usr/lib/hdg-disk/hdg-disk-helper`, jamais à un binaire voisin de l'appelant. Note : le durcissement systemd et les actions privilèges restent à valider sur une VM Arch réelle.
- Vérification préalable qu'aucun processus cible (Firefox, Chromium, VS Code…) ne tourne avant de toucher son cache, reconnu par un nom de répertoire entier.
- Corbeille FreeDesktop par défaut : renommage dans la corbeille personnelle, sinon dans celle du volume (`$top/.Trash/$uid` ou `$top/.Trash-$uid`), sinon copie. Le nom est réservé par création exclusive du `.trashinfo` ; la copie conserve liens symboliques, droits et dates, et refuse fichiers spéciaux et montages imbriqués. Un échec laisse la source intacte.
- Journal d'audit JSONL dans `~/.local/state/hdg-disk/actions.log`, et `/var/lib/hdg-disk/actions.log` pour le helper. Échecs compris. Un journal inaccessible est signalé par `ExecutionResult::audit_warning` sans masquer le résultat.
- Orphelins calculés comme `pacman -Qdtq` : installés comme dépendance et requis par aucun paquet, `optdepends` et `provides` compris.
- Un nom de fichier ou une étiquette de volume peut contenir des séquences d'échappement : la CLI écrit par `out!` et `err!`, qui les neutralisent (`hdg_disk_core::printable`).

## Fenêtre (`ui/` et `hdg-disk-gui`)

La fenêtre affiche, le programme Rust décide. `hdg-disk-gui` lance Quickshell sur `ui/`, et la fenêtre lance à son tour `hdg-disk-gui --bridge`, le pont. Ils se parlent par l'entrée et la sortie standard et s'arrêtent ensemble : aucun service ne reste.

```mermaid
flowchart LR
    CMD["hdg-disk ui\nhdg-disk-gui"] -- "lance, ou s'adresse à la fenêtre ouverte (IPC)" --> UI["Quickshell\nui/shell.qml"]
    UI -- "demandes : une ligne JSON" --> BRIDGE["hdg-disk-gui --bridge\narbre, vues, nettoyage"]
    BRIDGE -- "état de la vue affichée" --> UI
    BRIDGE -- "phrase secrète, par un tube" --> WORKER["--unlock-worker\nle temps d'un déverrouillage"]
    WORKER --> UDISKS["UDisks2"]
```

| Fichier de `crates/hdg-disk-gui/src` | Rôle |
| --- | --- |
| `main.rs`, `launch.rs` | Arguments ; ouverture, ou message à la fenêtre déjà ouverte |
| `bridge.rs`, `protocol.rs` | Boucle du pont ; liste fermée des demandes |
| `session/` | État du cadre et un fichier par vue |
| `session/cleanup.rs` | Simulation, confirmation et exécution d'un lot ; garde affichées les demandes qui ont échoué |
| `secret.rs`, `unlock.rs` | Phrase secrète et processus qui l'utilise |
| `treemap.rs` | Placement des rectangles |
| `marks.rs` | Éléments marqués, par chemin : un `NodeId` ne vaut que pour un scan |
| `text.rs` | Mise en forme et nettoyage des textes affichés |

| Dossier de `ui` | Rôle |
| --- | --- |
| `shell.qml` | Fenêtre, raccourcis, commandes `launch` et `toggle` |
| `services/Bridge.qml` | Lien avec le pont |
| `pages/`, `components/`, `theme/` | Vues, composants partagés, couleurs et tailles |

### Échanges

- L'état est découpé en sujets (`frame`, `sources`, `tree`, `map`…). Seuls ceux de la vue affichée sont préparés, et un sujet n'est envoyé que s'il a changé.
- Une longue liste n'envoie que ses lignes visibles : un dossier de 600 000 fichiers coûte 7 Kio par défilement.
- Une demande qui désigne une ligne porte le numéro du scan. Après un autre scan, elle est ignorée.
- Un nettoyage part d'une source ou d'éléments marqués, jamais d'un chemin ni d'une commande. Le pont simule, numérote la simulation, et n'exécute que celle qui est affichée. Un champ inconnu fait refuser la demande.
- Tous les textes passent par `UiText`, en `Text.PlainText`. Les caractères de contrôle d'un nom sont remplacés avant l'envoi.
- Fermer la fenêtre pendant une suppression la cache, puis attend la fin.

### Phrase secrète

QML ne sait pas effacer une chaîne, ni empêcher Qt d'en garder des copies : après l'envoi d'un champ de texte ordinaire, sept copies entières restaient lisibles dans la mémoire de Quickshell. La fenêtre ne reçoit donc jamais la phrase entière.

- Chaque frappe part vers le pont, puis le champ est vidé. La fenêtre affiche autant de points que le pont annonce de caractères.
- Le pont garde la phrase dans un tampon `Zeroizing` et l'écrit dans un tube vers `--unlock-worker`. Les copies faites par la bibliothèque D-Bus disparaissent avec ce processus.
- Le pont et ce processus sont marqués non vidables (`PR_SET_DUMPABLE`) : ni vidage mémoire, ni lecture par un autre programme du même utilisateur.
- Elle n'est ni dans les arguments, ni dans l'environnement, ni dans les journaux. Une ligne illisible est signalée sans son contenu.

Limites : un caractère isolé peut rester dans la mémoire de Quickshell, sans son rang dans la phrase, et une phrase collée y passe entière. Le compositeur voit toutes les frappes, comme pour toute application.

### Rendu

La treemap est peinte dans un seul `Canvas`, en mémoire (`Canvas.Image`). 5 000 rectangles demandent 20 ms ; autant d'éléments QML demandaient de 450 ms à 1,7 s. Aucun effet ne dépend d'un shader, et `hdg-disk-gui` choisit `QT_QUICK_BACKEND=software` si la variable est absente. `rhi` rétablit la carte graphique.

Les relevés « En direct » se font toutes les 1,5 s, quand cette vue est affichée et que le compositeur montre la fenêtre. Un refus de Polkit arrête le flux fanotify au lieu de redemander l'autorisation.

### Mesures

Même dossier personnel de 3,7 Gio, fenêtre 1280 × 800, sway sans écran, Ubuntu 26.04, Qt 6.10.2, Quickshell 0.3.2, sans carte graphique (llvmpipe). PSS lu dans `/proc/<pid>/smaps_rollup`, tous processus compris, après le premier scan.

| | 0.6.0, egui | 0.7.0 par défaut | 0.7.0, `rhi` |
| --- | --- | --- | --- |
| Première image | 84 ms | 160 ms | 270 ms |
| PSS | 122 Mio | 90 Mio | 220 Mio |
| Dont pont | | 7 Mio | 6 Mio |
| Processeur au repos, sur 5 s | 0 ms | 0 ms | 0 ms |

Quand un autre programme Quickshell tourne déjà, les bibliothèques sont partagées et le PSS descend à 64 Mio. Avec 5 millions de fichiers, l'arbre occupe 347 Mio dans le pont ; aucune partie n'en est copiée dans la fenêtre. Sur une vraie carte graphique, `rhi` donnera d'autres valeurs.

Défiler de 100 lignes en 3840 × 2160 demande 0,36 s de processeur, soit 4 ms par image.

| Taille | 0.6.0 | 0.7.0 |
| --- | --- | --- |
| Trois programmes et `ui/`, compressés (zstd 19) | 9,8 Mio | 6,7 Mio |
| Les mêmes, installés | 37 Mio | 26,7 Mio |

Le paquet entraîne en contrepartie `quickshell` (6 Mo), `qt6-declarative` (136 Mo), `qt6-base` (68 Mo) et `qt6-wayland` (5 Mo), déjà présents avec hdg-audio ou hdg-nm.

### Règles visuelles

- Aucun contour, cadre ni séparateur. La hiérarchie vient des espaces et de la taille du texte. Seul l'élément qui a le focus du clavier est cerné.
- Une surface plus claire est réservée à la ligne désignée, aux champs et à la modale.
- La couleur porte une information : catégorie, état ou évolution. Le reste est en nuances de gris.
- Une seule action principale par écran. Les actions répétées sur chaque ligne sont de simples textes.
- Une explication s'affiche là où elle sert : dans la ligne dépliée ou au survol.
- Tout tient en 360 × 400 et s'atteint au clavier.
- Le contenu occupe toute la largeur. Les tailles fixes sont des minimums : au-delà, la jauge grandit et relie le nom à ses valeurs.

Les couleurs viennent de la variante opaque de « Verre noir » (hdg-hyprland).

### Essais

`scripts/essais.sh` ouvre la vraie fenêtre dans sway sans écran, avec un clavier et une souris virtuels, un dossier personnel jetable et les disques simulés de `scripts/demo-volumes.sh`. Les captures vont dans `target/captures`. Polkit, le helper, Hyprland et les vrais disques ne sont pas couverts.

## Volumes et santé (`hdg-disk-volumes`)

UDisks2 est retenu plutôt que `mount`, `cryptsetup` et `smartctl` dans le helper : il gère déjà les droits par Polkit et les points de montage, et le helper garde sa liste fermée d'actions.

| Fichier | Rôle |
| --- | --- |
| `model.rs` | État typé du stockage, construit en une fois depuis `GetManagedObjects`. Ni D-Bus ni affichage |
| `client.rs` | Opérations, traduction des erreurs et surveillance |
| `props.rs` | Lecture tolérante des propriétés : une propriété absente vaut « inconnu » |
| `busy.rs` | Programmes qui retiennent un volume, d'après `/proc` |

- `watch` attend les signaux du service et relit l'état 200 ms après le dernier, 1 s au plus après le premier. Il n'y a aucune interrogation périodique.
- Un arrêt d'UDisks2 est attendu sans le relancer, et l'état est relu à son retour.
- `is_critical` protège les volumes du système. L'interface masque l'action, et le client la refuse aussi.
- Le démontage n'est jamais forcé. L'éjection démonte et verrouille chaque volume, puis éteint le disque ; elle s'arrête au premier échec.
- La phrase secrète est gardée dans `Zeroizing`. La GUI efface aussi l'historique d'annulation du champ de saisie. Les copies faites par la bibliothèque D-Bus et par UDisks2 échappent à ce contrôle.
- La santé affichée est la dernière connue d'UDisks2. Une nouvelle lecture peut réveiller le disque : elle n'est faite que sur demande.
- Les tests parlent en D-Bus réel à un faux service (`tests/support`), et `scripts/demo-volumes.sh` le met à disposition de la CLI et de la GUI. L'accord de Polkit et les vrais disques ne sont pas couverts.

## Agent de montage (`hdg-disk-agent`)

```mermaid
flowchart LR
    UDISKS["UDisks2"] -- signaux --> LOOP
    HYPR["Hyprland"] -- "verrouillé / déverrouillé" --> LOOP
    NOTIF["Serveur de notifications"] -- "bouton pressé" --> LOOP
    LOOP["Agent : un canal, une boucle"] --> POLICY["policy.rs : décision"]
    POLICY --> LOOP
    LOOP -- "montage, éjection" --> UDISKS
    LOOP -- "une notification par disque" --> NOTIF
    LOOP -- "xdg-open, hdg-disk-gui --unlock" --> APPS["Programmes ouverts à la demande"]
```

| Fichier | Rôle |
| --- | --- |
| `policy.rs` | Compare le nouvel état à la mémoire de l'agent et rend les actions. Ni D-Bus, ni horloge, ni entrée-sortie |
| `lib.rs` | Boucle d'événements et exécution des actions |
| `text.rs` | Textes et boutons, nettoyage des étiquettes |
| `notifications.rs` | `org.freedesktop.Notifications` |
| `lock.rs` | Verrouillage, par `hyprland-lock-notify-v1` |
| `launch.rs`, `settings.rs` | Programmes ouverts, réglages |

- **Identité** : un branchement est reconnu à l'objet du disque et à ses dates `TimeDetected` et `TimeMediaDetected`, un volume à son numéro de partition. `/dev/sdX` peut changer ou passer à un autre disque sans effet, et un retrait suivi d'un retour entre deux lectures reste visible. UDisks2 recalcule ces dates à son démarrage : après un redémarrage, l'objet seul compte.
- **Un seul essai** : chaque volume est traité une fois par branchement. Un échec n'est pas réessayé et un démontage volontaire est respecté. Relancer l'agent efface cette mémoire.
- **Volumes concernés** : `HintAuto` sans `HintSystem` ni `HintIgnore`, hors des disques qui portent un volume critique. Le contenu d'un conteneur chiffré est monté par celui qui le déverrouille.
- **Polkit** : le montage automatique passe `auth.no_user_interaction`. UDisks2 refuse au lieu d'ouvrir une demande.
- **Retrait** : UDisks2 annonce un démontage avant de retirer l'objet. `Update::mounts` garde cette annonce, même si la lecture suivante ne voit plus le disque : une éjection rapide n'est pas prise pour un arrachage.
- **Notifications** : la précédente est fermée au lieu d'être remplacée, car Quickshell met à jour un remplacement sans le réafficher. Sans serveur, la dernière de chaque disque attend son arrivée. Les boutons et l'échappement du balisage suivent `GetCapabilities`.
- **Verrouillage** : `LockedHint` de logind n'est tenu à jour ni par hyprlock, ni par hypridle, ni par Hyprland (sources lues le 2026-12-25). Le protocole d'Hyprland, qu'utilise hypridle, donne l'état réel du verrou. Son fichier XML (BSD-3-Clause) est inclus, car le crate qui le publie est sous LGPL-3.0.
- **Repos** : chaque fil attend un signal, sans minuterie. `Detail::Volumes` écarte les relevés SMART périodiques d'UDisks2.
- **Connexion perdue** : l'agent s'arrête en erreur et systemd le relance.
- **Unité sans durcissement** : le gestionnaire de fichiers ouvert depuis une notification en hériterait. `KillMode=process` le laisse ouvert quand l'agent s'arrête.

Mémoire au repos, 6 s après le démarrage, avec les disques simulés de `scripts/demo-volumes.sh`, lue dans `/proc/<pid>/smaps_rollup` (Ubuntu 24.04, sans compositeur ni serveur de notifications) :

| Programme | PSS | Dont mémoire anonyme |
| --- | --- | --- |
| `hdg-disk agent` | 4,6 à 5,3 Mio | 0,7 Mio |
| L'agent en binaire séparé | 3,1 Mio | 0,5 Mio |
| `udiskie` 2.5.2, sans icône | 23,1 Mio | 13,6 Mio |

L'écart avec un binaire séparé tient surtout à des pages de code, que le noyau peut reprendre : un binaire de plus n'est pas justifié. `strace` ne relève aucun appel système pendant 20 s de repos.

Les tests d'intégration lancent l'agent sur un bus privé avec un faux UDisks2, un faux serveur de notifications et un faux compositeur. Ils demandent `dbus-daemon`. Polkit, Hyprland et les vrais disques ne sont pas couverts.

## Mesure des gains

`estimated_bytes` et `bytes_freed` valent `None` (« inconnu ») quand aucune mesure n'est fiable. Aucune fraction forfaitaire n'est appliquée.

| Action | Avant exécution | Après exécution |
| --- | --- | --- |
| `paccache_keep2` | Taille des fichiers listés par `paccache -dvv`, sans doublon entre les deux passes | Cache mesuré avant et après |
| `journal_vacuum` | Taille au-delà de 500 Mio | Répertoire mesuré avant et après |
| `coredump_clean` | Fichiers de plus de 7 jours | Répertoire mesuré avant et après |
| `pacman_orphans_remove` | Taille installée | Taille installée |
| `docker_prune`, `podman_prune` | Inconnu | Ligne `Total reclaimed space` |
| `flatpak_unused`, `snapper_delete_old` | Inconnu | Inconnu |
| `cargo_gc`, cache `yay` | Inconnu | Répertoire mesuré avant et après |
| Mise à la corbeille | Taille récupérable au vidage | 0 |

Une mesure dont une partie est illisible est aussi « inconnue ».

## Commandes externes

`hdg-disk-sources::command` exécute les commandes de mesure en locale `C.UTF-8`, lit stdout et stderr pendant l'exécution et distingue outil absent, échec et délai dépassé (5 s, 30 s pour `paccache`). Un échec apparaît dans les notes de la source concernée ; un outil absent est ignoré.

## Historique (`redb`)

- Propriétaires indexés par `(scan, couche, nom)` : deux couches peuvent porter le même nom.
- Les codes de couche (`layer_code`) sont stables et ne doivent jamais être réattribués.
- Rétention par racine, appliquée à chaque enregistrement : les 5 derniers scans, puis un par jour sur une semaine, un par semaine sur huit et un par mois sur un an.
- La base est compactée quand elle dépasse 16 Mio et que plus de la moitié est vide.

## Formats persistants

Chaque fichier `zstd` commence par la version de son propre format (`hdg-disk-index/src/snapshot.rs`). Changer une structure impose d'incrémenter sa version : le fichier ancien est alors ignoré et recalculé.

## Intégration et livraison

| Workflow | Déclencheur | Rôle |
| --- | --- | --- |
| `ci.yml` | PR et fusion, hors documentation seule | Versions, format, Clippy, tests, `io_uring` |
| `audit.yml` | Dépendances modifiées, chaque semaine | `cargo-deny` selon `deny.toml` |
| `package.yml` | Empaquetage modifié, appelé par la release | `scripts/package.sh` : paquet Arch et archive portable |
| `release.yml` | Tag `v*` | Contrôle du tag, paquets, empreintes, attestation, publication |
| `site.yml` | `site/` modifié sur `main` | Publication sur GitHub Pages |

Les actions sont épinglées par SHA et chaque workflow n'a que les droits de lecture, sauf la publication. Seule la branche `main` écrit le cache Cargo.

Le site est statique, sans dépendance ni étape de construction : contenu dans `site/data.js`, comportement dans `site/app.js`. Il est à mettre à jour avec les commandes et l'architecture qu'il décrit.

## Risques et parades

| Risque | Parade implémentée |
| --- | --- |
| Quotas btrfs désactivés | Seuls les vrais snapshots sont comptés (`btrfs subvolume list -s`). Détection d'échec de `btrfs qgroup show`, repli mesuré et note explicite vers `btrfs quota enable` / `btrfs filesystem du` |
| Débordement de file `fanotify` | Gestion explicite de `FAN_Q_OVERFLOW` : incrément du compteur, événement `OVERFLOW_RESCAN_NEEDED` et invitation au rescan |
| Surface d'attaque du helper root | API D-Bus fermée sans chemin libre + vérification Polkit `auth_admin_keep` |
| Heuristique XDG imparfaite | Confiance affichée + éditeur d'alias utilisateur dans `~/.config/hdg-disk/aliases.toml` |
