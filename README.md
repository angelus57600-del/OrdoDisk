# OrdoDisk

**OrdoDisk** est un organisateur intelligent de disque pour Windows, réécrit entièrement en **Rust natif** (`eframe` / `egui`) en un exécutable autonome (`OrdoDisk.exe`).

## Fonctionnalités

- **Analyse en lecture seule** : scanne un disque (`Prudent` ou `Complet`) ou un dossier personnalisé sans rien modifier sans votre validation.
- **Score d'organisation (0–100)** : évalue l'état du disque avec détail des pénalités (fichiers isolés, Bureau encombré, projets non rangés, téléchargements anciens, dossiers en doublon).
- **Protection stricte** : exclut automatiquement les dossiers Windows (`Windows`, `Program Files`, `AppData`, `$Recycle.Bin`, etc.), les bibliothèques de jeux (`Steam`, `Epic Games`, etc.), les logiciels portables (`.exe` + `.dll`) et les extensions système.
- **Tri intelligent par catégories & sous-catégories** : Images (*Captures d'écran, Fonds d'écran, Images IA, Illustrations, Photos*), Vidéos (*Clips, Enregistrements, Films & Séries*), Musique, Documents (*Administratif, Livres & Guides, Notes*), Archives, Logiciels (installateurs) et Code.
- **Déplacement sécurisé & annulable** : renommage atomique sur le même volume ou copie avec vérification de la taille en octets avant suppression, gestion des collisions (`nom (1).ext`), et historique persistant dans `%APPDATA%\OrdoDisk\history.json` avec bouton **Annuler le dernier déplacement**.

## Compilation

```powershell
cd ordodisk_rs
cargo build --release
```
