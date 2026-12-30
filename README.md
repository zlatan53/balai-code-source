# Balai

Fait de la place sur les disques de ce PC. Rien ne sort du PC : l'appli ne se connecte jamais à Internet.

- **Bilan** : combien on peut récupérer, et par où commencer.
- **Nettoyage** : caches et fichiers temporaires connus, effacés pour de bon.
- **Gros fichiers** : tout ce qui dépasse 50 Mo, avec un conseil. Recherche (Ctrl+F), filtres, tri par colonne.
  Ce qu'on coche part à la corbeille.
- **Carte du disque** : chaque dossier est un bloc, sa surface est son poids.

## Installer

Lancer `BalaiSetup.exe`. Pas besoin de droits administrateur. L'installateur n'est pas signé par un certificat
payant : Windows peut afficher « Windows a protégé votre ordinateur » (Informations complémentaires, puis
Exécuter quand même). Désinstaller : Paramètres de Windows, Applications installées.

## Compiler soi-même

Pour ne pas dépendre de l'installateur tout fait. Il faut Windows 10 ou 11, plusieurs Go libres et un peu de patience.

1. Installer les outils, une seule fois, dans PowerShell (Rust, Git et le compilateur C++ de Microsoft) :

   ```powershell
   winget install -e --id Rustlang.Rustup
   winget install -e --id Git.Git
   winget install -e --id Microsoft.VisualStudio.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```

2. Fermer PowerShell, le rouvrir, puis récupérer le code :

   ```powershell
   git clone https://github.com/zlatan53/balai-code-source.git
   cd balai-code-source
   ```

3. Compiler, puis lancer l'installateur obtenu :

   ```powershell
   cargo build --locked --profile dist -p balai
   Copy-Item target\dist\balai.exe target\dist\BalaiSetup.exe
   .\target\dist\BalaiSetup.exe
   ```

Si Rust est déjà installé : `rustup update` (version 1.96 au moins). Pour mettre à jour Balai : `git pull`, puis l'étape 3.

Le « Contrôle intelligent des applications » de Windows 11, s'il est activé, peut aussi bloquer un programme compilé
sur le PC, car il n'est pas signé.

## Développer

- Lancer : `cargo run --release`
- Tests : `cargo test --workspace` (captures d'écran dans `target/captures`)
- Captures avec le vrai disque, sans rien supprimer : `cargo test -p balai -- --ignored real`
- La barre de progression sur une vraie suppression : `cargo test -p balai -- --ignored big_folder`
- Installateur : `powershell -ExecutionPolicy Bypass -File .\build-installer.ps1` (`-Publier` pour le mettre en ligne)
- Vraie corbeille (y laisse un fichier d'essai) : `cargo test -p balai-core -- --ignored`
- Voir l'analyse sans rien toucher : `cargo run --release -p balai-core --example analyse`

`core/` est le moteur, sans interface : `scan.rs` mesure, `clues.rs` relève les indices (jeux lancés, applis
installées), `advice.rs` conseille, `twins.rs` trouve copies et archives extraites, `clean.rs` nettoie,
`trash.rs` met à la corbeille. `src/` est l'appli egui, un écran par fichier dans `src/views/`.
Un seul exécutable : nommé `BalaiSetup.exe`, il s'installe (`install.rs`).

## Garde-fous

- Un fichier personnel n'est jamais « sans risque » à cause de son âge seul. Il faut une preuve : copie exacte
  (comparée octet par octet), archive déjà extraite, vieil installateur, téléchargement inachevé.
- La preuve (l'autre copie, le dossier extrait) est revérifiée juste avant de mettre à la corbeille.
- `advice::is_protected` refuse Windows, les applis, `AppData`, le Coffre et les dossiers personnels
  eux-mêmes, quoi qu'aient dit les conseils.
- Un dossier de cache est renommé avant d'être effacé : si une appli s'en sert, Windows refuse et on le laisse.
- La barre de progression suit la place libre du disque : elle ne change rien à la façon d'effacer.
- Les liens et jonctions ne sont jamais suivis.

## Limites

- Les tailles sont approchées : un fichier présent à deux endroits par « lien physique » (surtout dans
  Windows) compte deux fois.
- Sans droits administrateur, certains dossiers ne sont pas mesurés.
- La date du dernier lancement d'un jeu vient de Windows. Sans elle, Balai se rabat sur les dates des fichiers.

## Licence

[GPL-3.0](LICENSE) : tu peux utiliser, modifier et partager ce code ; une version modifiée que tu distribues
doit rester sous la même licence, avec son code source.
