# OrdoDisk

**OrdoDisk** est un organisateur intelligent de disque pour Windows, macOS et Linux, réécrit entièrement en **Rust natif** (`eframe` / `egui`) en un exécutable autonome (`OrdoDisk.exe`).

## Fonctionnalités

- **Analyse en lecture seule** : scanne un disque (`Prudent` ou `Complet`) ou un dossier personnalisé sans rien modifier sans votre validation.
- **Score d'organisation (0–100)** : évalue l'état du disque avec détail des pénalités (fichiers isolés, Bureau encombré, projets non rangés, téléchargements anciens, dossiers en doublon).
- **Protection stricte** : exclut automatiquement les dossiers Windows (`Windows`, `Program Files`, `AppData`, `$Recycle.Bin`, etc.), les bibliothèques de jeux (`Steam`, `Epic Games`, etc.), les logiciels portables (`.exe` + `.dll`) et les extensions système.
- **Tri intelligent par catégories & sous-catégories** : Images (*Captures d'écran, Fonds d'écran, Images IA, Illustrations, Photos*), Vidéos (*Clips, Enregistrements, Films & Séries*), Musique, Documents (*Administratif, Livres & Guides, Notes*), Archives, Logiciels (installateurs) et Code.
- **Déplacement sécurisé & annulable** : renommage atomique sur le même volume ou copie avec vérification de la taille en octets avant suppression, gestion des collisions (`nom (1).ext`), et historique persistant dans `%APPDATA%\OrdoDisk\history.json` avec bouton **Annuler le dernier déplacement**.

## Téléchargement

- **Windows (64 bits)** : [`OrdoDisk.exe`](OrdoDisk.exe).
- **Linux (x64)** : `OrdoDisk-Linux-x64.tar.gz`. Extraire puis lancer `./OrdoDisk/OrdoDisk`, ou `./OrdoDisk/install.sh` pour l'ajouter au menu des applications.
- **macOS** : `OrdoDisk-macOS-AppleSilicon.zip` (puces M1 et suivantes) ou `OrdoDisk-macOS-Intel.zip`. Extraire puis ouvrir `OrdoDisk.app`. L'application n'est pas signée par Apple : au premier lancement, autorisez-la dans *Réglages Système > Confidentialité et sécurité*.

Ces paquets sont fabriqués par GitHub Actions ([`build.yml`](.github/workflows/build.yml)). Ils sont disponibles dans l'onglet **Actions** (connexion GitHub requise) et joints aux [Releases](https://github.com/angelus57600-del/OrdoDisk/releases) à chaque nouvelle étiquette `v*`.

Limites actuelles sur macOS et Linux : l'espace disque et la vérification des mises à jour ne sont pas encore pris en charge.

## Compilation

```powershell
cd ordodisk_rs
cargo build --release
```
