use crate::classifier::{build_destination, classify_extension, detect_subcategory, folder_alias_canonical};
use crate::model::{
    AnalysisResult, AppSettings, Category, CategoryStat, DriveInfo, FileSuggestion,
    FolderMergeSuggestion, ProjectSuggestion, ScanMode, ScoreBreakdown,
};
use crate::safety::{
    detect_project_folder, is_known_user_folder, is_safe_to_move_file, is_software_folder,
    is_system_or_protected_path, user_home_dir,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use walkdir::WalkDir;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        lpDirectoryName: *const u16,
        lpFreeBytesAvailableToCaller: *mut u64,
        lpTotalNumberOfBytes: *mut u64,
        lpTotalNumberOfFreeBytes: *mut u64,
    ) -> i32;

    fn GetVolumeInformationW(
        lpRootPathName: *const u16,
        lpVolumeNameBuffer: *mut u16,
        nVolumeNameSize: u32,
        lpVolumeSerialNumber: *mut u32,
        lpMaximumComponentLength: *mut u32,
        lpFileSystemFlags: *mut u32,
        lpFileSystemNameBuffer: *mut u16,
        nFileSystemNameSize: u32,
    ) -> i32;
}

pub fn get_volume_name(root: &str) -> String {
    #[cfg(windows)]
    {
        let mut wide: Vec<u16> = root.encode_utf16().collect();
        if !root.ends_with('\\') {
            wide.push('\\' as u16);
        }
        wide.push(0);
        let mut vol_buf = [0u16; 260];
        let ok = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                vol_buf.as_mut_ptr(),
                vol_buf.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok != 0 {
            let len = vol_buf.iter().position(|&c| c == 0).unwrap_or(vol_buf.len());
            return String::from_utf16_lossy(&vol_buf[..len]).trim().to_string();
        }
    }
    String::new()
}

pub fn get_drive_space(root: &str) -> (u64, u64) {
    #[cfg(windows)]
    {
        let mut wide: Vec<u16> = root.encode_utf16().collect();
        if !root.ends_with('\\') {
            wide.push('\\' as u16);
        }
        wide.push(0);
        let mut avail: u64 = 0;
        let mut total: u64 = 0;
        let mut free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free)
        };
        if ok != 0 {
            return (total, free);
        }
    }
    (0, 0)
}

pub fn list_available_drives() -> Vec<DriveInfo> {
    #[cfg(windows)]
    {
        let mut out = Vec::new();
        for c in b'A'..=b'Z' {
            let letter = format!("{}:", c as char);
            let root = format!("{}\\", letter);
            if Path::new(&root).exists() {
                let (total_bytes, free_bytes) = get_drive_space(&root);
                let volume_name = get_volume_name(&root);
                out.push(DriveInfo {
                    letter,
                    volume_name,
                    total_bytes,
                    free_bytes,
                });
            }
        }
        if out.is_empty() {
            out.push(DriveInfo {
                letter: "C:".to_string(),
                volume_name: String::new(),
                total_bytes: 0,
                free_bytes: 0,
            });
        }
        out
    }
    #[cfg(not(windows))]
    {
        let mut out = Vec::new();
        if let Some(home) = user_home_dir() {
            out.push(DriveInfo {
                letter: home.to_string_lossy().to_string(),
                volume_name: "Dossier personnel".to_string(),
                total_bytes: 0,
                free_bytes: 0,
            });
        }
        out.push(DriveInfo {
            letter: "/".to_string(),
            volume_name: "Racine système".to_string(),
            total_bytes: 0,
            free_bytes: 0,
        });
        for mount_base in ["/Volumes", "/mnt", "/media"] {
            if let Ok(entries) = fs::read_dir(mount_base) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Volume")
                            .to_string();
                        out.push(DriveInfo {
                            letter: p.to_string_lossy().to_string(),
                            volume_name: name,
                            total_bytes: 0,
                            free_bytes: 0,
                        });
                    }
                }
            }
        }
        out
    }
}

pub enum ScanEvent {
    Progress(String, usize),
    Finished(AnalysisResult),
    Cancelled,
}

pub fn run_scan(
    root_path: PathBuf,
    root_label: String,
    mode: ScanMode,
    settings: AppSettings,
    cancel: Arc<AtomicBool>,
    tx: Sender<ScanEvent>,
) {
    let start = Instant::now();
    let mut total_files = 0usize;
    let mut total_dirs = 0usize;
    let mut total_bytes = 0u64;
    let mut protected_skipped = 0usize;
    let mut category_stats: HashMap<Category, CategoryStat> = HashMap::new();
    let mut isolated_files: Vec<FileSuggestion> = Vec::new();
    let mut old_downloads: Vec<FileSuggestion> = Vec::new();
    let mut project_suggestions: Vec<ProjectSuggestion> = Vec::new();
    let mut alias_buckets: HashMap<(PathBuf, &'static str, Category), Vec<(PathBuf, usize, u64)>> =
        HashMap::new();

    let target_root = settings
        .custom_target_root
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            user_home_dir()
                .map(|h| h.join("OrdoDisk_Sorted"))
                .unwrap_or_else(|| root_path.join("OrdoDisk_Sorted"))
        });

    let old_cutoff = Duration::from_secs(settings.old_download_days.max(1) * 86_400);
    let now = SystemTime::now();

    let scan_roots: Vec<(PathBuf, usize)> = match mode {
        ScanMode::Prudent => {
            let mut roots = Vec::new();
            if let Some(home) = user_home_dir() {
                let home_drive = home
                    .to_string_lossy()
                    .chars()
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                let req_drive = root_path
                    .to_string_lossy()
                    .chars()
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                if home_drive == req_drive {
                    for sub in ["Desktop", "Bureau", "Downloads", "Téléchargements", "Documents"] {
                        let p = home.join(sub);
                        if p.exists() && p.is_dir() {
                            roots.push((p, 3));
                        }
                    }
                }
            }
            if !roots.iter().any(|(p, _)| p == &root_path) {
                roots.push((root_path.clone(), 2));
            }
            roots
        }
        ScanMode::Complet => vec![(root_path.clone(), 16)],
        ScanMode::CustomFolder => vec![(root_path.clone(), 16)],
    };

    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    let mut seen_projects: HashSet<PathBuf> = HashSet::new();
    let mut last_emit = Instant::now();

    for (base_dir, max_depth) in scan_roots {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(ScanEvent::Cancelled);
            return;
        }

        let mut it = WalkDir::new(&base_dir)
            .max_depth(max_depth)
            .follow_links(false)
            .into_iter();

        while let Some(entry_res) = it.next() {
            if cancel.load(Ordering::Relaxed) {
                let _ = tx.send(ScanEvent::Cancelled);
                return;
            }
            let Ok(entry) = entry_res else {
                continue;
            };
            let path = entry.path().to_path_buf();

            if entry.file_type().is_dir() {
                if path != base_dir
                    && is_system_or_protected_path(&path, &settings.custom_excluded_dirs)
                {
                    protected_skipped += 1;
                    it.skip_current_dir();
                    continue;
                }
                total_dirs += 1;

                if last_emit.elapsed() >= Duration::from_millis(90) {
                    let _ = tx.send(ScanEvent::Progress(
                        path.to_string_lossy().to_string(),
                        total_files,
                    ));
                    last_emit = Instant::now();
                }

                if path != base_dir && is_software_folder(&path) {
                    protected_skipped += 1;
                    it.skip_current_dir();
                    continue;
                }

                if path != base_dir && !seen_projects.contains(&path) {
                    if let Some(proj_type) = detect_project_folder(&path) {
                        seen_projects.insert(path.clone());
                        let (fcount, fbytes) = quick_dir_size(&path);
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Projet")
                            .to_string();
                        let dest = target_root.join("Projets").join(&name);
                        if path != dest {
                            project_suggestions.push(ProjectSuggestion {
                                selected: false,
                                source: path.clone(),
                                destination: dest,
                                name,
                                project_type: proj_type,
                                file_count: fcount,
                                total_bytes: fbytes,
                            });
                        }
                        it.skip_current_dir();
                        continue;
                    }
                }

                // Détection dossiers alias (doublons potentiels dans le même parent)
                if path != base_dir && !is_known_user_folder(&path) {
                    if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
                        if let Some((canonical, cat)) = folder_alias_canonical(fname) {
                            if let Some(parent) = path.parent() {
                                let (fcount, fbytes) = quick_dir_size(&path);
                                if fcount > 0 {
                                    alias_buckets
                                        .entry((parent.to_path_buf(), canonical, cat))
                                        .or_default()
                                        .push((path.clone(), fcount, fbytes));
                                }
                            }
                        }
                    }
                }
                continue;
            }

            if !entry.file_type().is_file() || !seen_paths.insert(path.clone()) {
                continue;
            }

            let meta = match fs::metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let size = meta.len();
            total_files += 1;
            total_bytes += size;

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            let Some(cat) = classify_extension(&ext) else {
                continue;
            };

            let stat = category_stats.entry(cat).or_default();
            stat.count += 1;
            stat.total_bytes += size;

            if cat == Category::Code && !settings.include_code_in_sort {
                continue;
            }

            if is_safe_to_move_file(&path, &settings.custom_excluded_dirs).is_err() {
                protected_skipped += 1;
                continue;
            }

            let filename = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("fichier");
            let subcat = detect_subcategory(cat, filename);
            let dest = build_destination(
                &target_root,
                cat,
                &subcat,
                filename,
                settings.use_subcategories,
            );
            if path == dest {
                continue;
            }

            let in_downloads = is_in_downloads(&path);
            let is_old = in_downloads
                && meta
                    .modified()
                    .ok()
                    .and_then(|m| now.duration_since(m).ok())
                    .map(|age| age >= old_cutoff)
                    .unwrap_or(false);

            let in_desktop = is_in_desktop(&path);
            let at_drive_root = path
                .parent()
                .map(|p| p == root_path)
                .unwrap_or(false);

            if is_old {
                old_downloads.push(FileSuggestion {
                    selected: true,
                    source: path,
                    destination: dest,
                    category: cat,
                    subcategory: subcat,
                    size_bytes: size,
                    reason: format!("Téléchargement ancien (> {} j)", settings.old_download_days),
                    is_old_download: true,
                });
            } else if in_desktop || in_downloads || at_drive_root || mode == ScanMode::CustomFolder {
                let reason = if in_desktop {
                    "Fichier isolé sur le Bureau".to_string()
                } else if in_downloads {
                    "Fichier dans Téléchargements".to_string()
                } else if at_drive_root {
                    "Fichier isolé à la racine".to_string()
                } else {
                    "Fichier à classer".to_string()
                };
                isolated_files.push(FileSuggestion {
                    selected: true,
                    source: path,
                    destination: dest,
                    category: cat,
                    subcategory: subcat,
                    size_bytes: size,
                    reason,
                    is_old_download: false,
                });
            }
        }
    }

    let mut folder_merges: Vec<FolderMergeSuggestion> = Vec::new();
    for ((parent, canonical, _cat), mut dirs) in alias_buckets {
        if dirs.len() >= 2 {
            dirs.sort_by(|a, b| b.1.cmp(&a.1));
            let target = parent.join(canonical);
            for (src, fcount, fbytes) in dirs {
                if src != target {
                    folder_merges.push(FolderMergeSuggestion {
                        selected: true,
                        source: src,
                        target: target.clone(),
                        canonical_name: canonical.to_string(),
                        file_count: fcount,
                        total_bytes: fbytes,
                    });
                }
            }
        }
    }

    let score = compute_score(
        &isolated_files,
        &old_downloads,
        &project_suggestions,
        &folder_merges,
    );

    let result = AnalysisResult {
        root_label,
        mode,
        total_files_scanned: total_files,
        total_dirs_scanned: total_dirs,
        total_bytes_scanned: total_bytes,
        protected_skipped,
        category_stats,
        isolated_files,
        old_downloads,
        project_suggestions,
        folder_merges,
        score,
        duration_secs: start.elapsed().as_secs_f32(),
    };

    let _ = tx.send(ScanEvent::Finished(result));
}

fn quick_dir_size(dir: &Path) -> (usize, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    for entry in WalkDir::new(dir).max_depth(4).into_iter().flatten() {
        if entry.file_type().is_file() {
            count += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
        if count >= 2000 {
            break;
        }
    }
    (count, bytes)
}

fn is_in_desktop(path: &Path) -> bool {
    let s = path
        .parent()
        .map(|p| p.to_string_lossy().to_lowercase().replace('\\', "/"))
        .unwrap_or_default();
    s.ends_with("/desktop") || s.ends_with("/bureau")
}

fn is_in_downloads(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase().replace('\\', "/");
    s.contains("/downloads/") || s.contains("/téléchargements/")
}

fn compute_score(
    isolated: &[FileSuggestion],
    old_dl: &[FileSuggestion],
    projects: &[ProjectSuggestion],
    merges: &[FolderMergeSuggestion],
) -> ScoreBreakdown {
    let isolated_penalty = (isolated.len() / 2).min(30) as u8;
    let desktop_count = isolated.iter().filter(|f| is_in_desktop(&f.source)).count();
    let desktop_penalty = (desktop_count * 2).min(20) as u8;
    let project_penalty = (projects.len() * 5).min(20) as u8;
    let download_penalty = (old_dl.len() / 3).min(15) as u8;
    let merge_penalty = (merges.len() * 5).min(15) as u8;

    let total_penalty =
        isolated_penalty + desktop_penalty + project_penalty + download_penalty + merge_penalty;
    let total = 100u8.saturating_sub(total_penalty);

    let label = match total {
        0..=19 => "Chaos total",
        20..=39 => "Très désorganisé",
        40..=59 => "Désorganisé",
        60..=74 => "Acceptable",
        75..=89 => "Bien organisé",
        _ => "Parfaitement rangé",
    }
    .to_string();

    ScoreBreakdown {
        total,
        isolated_penalty,
        desktop_penalty,
        project_penalty,
        download_penalty,
        merge_penalty,
        label,
    }
}
