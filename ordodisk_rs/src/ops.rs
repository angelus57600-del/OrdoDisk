use crate::model::{
    AppSettings, FileSuggestion, FolderMergeSuggestion, HistoryEntry, OrgReport, ProjectSuggestion,
};
use crate::safety::is_safe_to_move_file;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|| PathBuf::from("."));

    let dir = base.join("OrdoDisk");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_settings() -> AppSettings {
    let path = app_data_dir().join("settings.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) {
    let path = app_data_dir().join("settings.json");
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(path, json);
    }
}

pub fn load_history() -> Vec<HistoryEntry> {
    let path = app_data_dir().join("history.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_history(entries: &[HistoryEntry]) {
    let path = app_data_dir().join("history.json");
    if let Ok(json) = serde_json::to_string_pretty(entries) {
        let _ = fs::write(path, json);
    }
}

fn timestamp_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Format compact lisible sans dépendance chrono
    let days = secs / 86400;
    let rem = secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    format!("J+{} {:02}:{:02}:{:02}", days, h, m, s)
}

pub fn resolve_conflict(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("fichier");
    let ext = dest.extension().and_then(|e| e.to_str()).unwrap_or("");
    let mut counter = 1usize;
    loop {
        let name = if ext.is_empty() {
            format!("{} ({})", stem, counter)
        } else {
            format!("{} ({}).{}", stem, counter, ext)
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Déplace un fichier de manière sécurisée :
/// 1. Tente `fs::rename` (instantané sur le même volume).
/// 2. Sinon copie + vérifie la taille en octets avant de supprimer la source.
pub fn verified_move_file(src: &Path, dst: &Path) -> Result<PathBuf, String> {
    if !src.exists() {
        return Err(format!("Source introuvable : {}", src.display()));
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Création dossier : {}", e))?;
    }
    let final_dst = resolve_conflict(dst);

    if fs::rename(src, &final_dst).is_ok() {
        return Ok(final_dst);
    }

    let src_len = fs::metadata(src)
        .map(|m| m.len())
        .map_err(|e| format!("Lecture métadonnées : {}", e))?;
    fs::copy(src, &final_dst).map_err(|e| format!("Copie : {}", e))?;
    let dst_len = fs::metadata(&final_dst)
        .map(|m| m.len())
        .map_err(|e| format!("Vérification copie : {}", e))?;

    if src_len != dst_len {
        let _ = fs::remove_file(&final_dst);
        return Err("Taille différente après copie — original conservé".to_string());
    }

    fs::remove_file(src).map_err(|e| format!("Suppression original : {}", e))?;
    Ok(final_dst)
}

pub enum OrgEvent {
    Progress(String, usize, usize),
    Finished(OrgReport, Vec<HistoryEntry>),
}

pub fn execute_organization(
    files: Vec<FileSuggestion>,
    downloads: Vec<FileSuggestion>,
    projects: Vec<ProjectSuggestion>,
    merges: Vec<FolderMergeSuggestion>,
    custom_excluded: Vec<String>,
    cancel: Arc<AtomicBool>,
    tx: Sender<OrgEvent>,
) {
    let mut report = OrgReport::default();
    let mut new_history: Vec<HistoryEntry> = Vec::new();

    let total = files.len() + downloads.len() + projects.len() + merges.len();
    let mut current = 0usize;

    for item in files.into_iter().chain(downloads.into_iter()) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        current += 1;
        let _ = tx.send(OrgEvent::Progress(
            item.source.to_string_lossy().to_string(),
            current,
            total,
        ));

        if let Err(reason) = is_safe_to_move_file(&item.source, &custom_excluded) {
            report.failed += 1;
            report.errors.push(format!("{}: {}", item.source.display(), reason));
            continue;
        }

        match verified_move_file(&item.source, &item.destination) {
            Ok(final_dst) => {
                if item.is_old_download {
                    report.downloads_moved += 1;
                } else {
                    report.files_moved += 1;
                }
                report.bytes_moved += item.size_bytes;
                new_history.push(HistoryEntry {
                    date: timestamp_now(),
                    kind: if item.is_old_download {
                        "Téléchargement".to_string()
                    } else {
                        "Fichier".to_string()
                    },
                    source: item.source.to_string_lossy().to_string(),
                    destination: final_dst.to_string_lossy().to_string(),
                    category: item.category.label().to_string(),
                });
            }
            Err(e) => {
                report.failed += 1;
                report.errors.push(format!("{}: {}", item.source.display(), e));
            }
        }
    }

    for proj in projects {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        current += 1;
        let _ = tx.send(OrgEvent::Progress(
            proj.source.to_string_lossy().to_string(),
            current,
            total,
        ));
        let final_dst = resolve_conflict(&proj.destination);
        if let Some(parent) = final_dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::rename(&proj.source, &final_dst).is_ok() {
            report.projects_moved += 1;
            report.bytes_moved += proj.total_bytes;
            new_history.push(HistoryEntry {
                date: timestamp_now(),
                kind: "Projet".to_string(),
                source: proj.source.to_string_lossy().to_string(),
                destination: final_dst.to_string_lossy().to_string(),
                category: proj.project_type,
            });
        } else {
            report.failed += 1;
            report.errors.push(format!(
                "Impossible de déplacer le projet {} (fichiers peut-être ouverts ou autre disque)",
                proj.name
            ));
        }
    }

    for merge in merges {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        current += 1;
        let _ = tx.send(OrgEvent::Progress(
            merge.source.to_string_lossy().to_string(),
            current,
            total,
        ));
        let mut moved_any = false;
        for entry in WalkDir::new(&merge.source).into_iter().flatten() {
            if entry.file_type().is_file() {
                let rel = entry
                    .path()
                    .strip_prefix(&merge.source)
                    .unwrap_or(entry.path());
                let dst = merge.target.join(rel);
                if let Ok(final_dst) = verified_move_file(entry.path(), &dst) {
                    moved_any = true;
                    new_history.push(HistoryEntry {
                        date: timestamp_now(),
                        kind: "Fusion".to_string(),
                        source: entry.path().to_string_lossy().to_string(),
                        destination: final_dst.to_string_lossy().to_string(),
                        category: merge.canonical_name.clone(),
                    });
                }
            }
        }
        if moved_any {
            let _ = fs::remove_dir_all(&merge.source);
            report.merges_done += 1;
        }
    }

    let _ = tx.send(OrgEvent::Finished(report, new_history));
}

pub fn undo_last_entry(history: &mut Vec<HistoryEntry>) -> Result<String, String> {
    let Some(last) = history.last().cloned() else {
        return Err("Aucun déplacement à annuler".to_string());
    };
    let current_pos = PathBuf::from(&last.destination);
    let original_pos = PathBuf::from(&last.source);
    if !current_pos.exists() {
        return Err(format!("Élément introuvable : {}", current_pos.display()));
    }
    if last.kind == "Projet" {
        if let Some(parent) = original_pos.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::rename(&current_pos, &original_pos)
            .map_err(|e| format!("Erreur annulation projet : {}", e))?;
    } else {
        verified_move_file(&current_pos, &original_pos)?;
    }
    history.pop();
    save_history(history);
    Ok(format!(
        "Annulé : {}",
        original_pos
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("élément")
    ))
}

pub fn reveal_in_explorer(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        if path.is_dir() {
            let _ = Command::new("explorer").arg(path).spawn();
        } else {
            let arg = format!("/select,{}", path.display());
            let _ = Command::new("explorer").arg(arg).spawn();
        }
    }
    #[cfg(target_os = "macos")]
    {
        if path.is_dir() {
            let _ = Command::new("open").arg(path).spawn();
        } else {
            let _ = Command::new("open").arg("-R").arg(path).spawn();
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[derive(Debug, Clone)]
pub enum UpdateStatus {
    UpToDate(String),
    Available { version: String, url: String },
    Info(String),
}

pub fn check_for_updates(manifest_url: &str) -> UpdateStatus {
    let current_ver = env!("CARGO_PKG_VERSION");
    let trimmed = manifest_url.trim();
    if trimmed.is_empty() {
        return UpdateStatus::Info(format!(
            "Version actuelle : v{} — aucune URL de mise à jour distante configurée (mode 100 % hors ligne).",
            current_ver
        ));
    }

    #[cfg(windows)]
    {
        let ps_cmd = format!(
            "try {{ $r = Invoke-RestMethod -Uri '{}' -TimeoutSec 8 -UseBasicParsing; if ($r.tag_name) {{ \"$($r.tag_name)|$($r.html_url)\" }} elseif ($r.version) {{ \"$($r.version)|$($r.url)\" }} else {{ 'INVALID' }} }} catch {{ 'ERR:' + $_.Exception.Message }}",
            trimmed.replace('\'', "''")
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .output();

        match out {
            Ok(o) => {
                let txt = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if let Some(err) = txt.strip_prefix("ERR:") {
                    return UpdateStatus::Info(format!("Impossible de vérifier : {}", err));
                }
                if let Some((ver_raw, url_raw)) = txt.split_once('|') {
                    let remote_ver = ver_raw.trim().trim_start_matches('v');
                    if !remote_ver.is_empty() && remote_ver != current_ver {
                        return UpdateStatus::Available {
                            version: remote_ver.to_string(),
                            url: url_raw.trim().to_string(),
                        };
                    }
                    return UpdateStatus::UpToDate(current_ver.to_string());
                }
                UpdateStatus::Info("Réponse du serveur de mise à jour non reconnue.".to_string())
            }
            Err(e) => UpdateStatus::Info(format!("Erreur de vérification : {}", e)),
        }
    }
    #[cfg(not(windows))]
    {
        UpdateStatus::UpToDate(current_ver.to_string())
    }
}
