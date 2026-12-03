use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Images,
    Videos,
    Music,
    Documents,
    Archives,
    Logiciels,
    Code,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Images,
        Category::Videos,
        Category::Music,
        Category::Documents,
        Category::Archives,
        Category::Logiciels,
        Category::Code,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Images => "Images",
            Category::Videos => "Vidéos",
            Category::Music => "Musique",
            Category::Documents => "Documents",
            Category::Archives => "Archives",
            Category::Logiciels => "Logiciels",
            Category::Code => "Code",
        }
    }

    pub fn folder_name(self) -> &'static str {
        match self {
            Category::Images => "Images",
            Category::Videos => "Videos",
            Category::Music => "Music",
            Category::Documents => "Documents",
            Category::Archives => "Archives",
            Category::Logiciels => "Logiciels",
            Category::Code => "Code",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Category::Images => "[IMG]",
            Category::Videos => "[VID]",
            Category::Music => "[AUD]",
            Category::Documents => "[DOC]",
            Category::Archives => "[ARC]",
            Category::Logiciels => "[APP]",
            Category::Code => "[DEV]",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMode {
    Prudent,
    Complet,
    CustomFolder,
}

impl ScanMode {
    pub fn label(self) -> &'static str {
        match self {
            ScanMode::Prudent => "Prudent (Bureau, Téléchargements, Documents, racine)",
            ScanMode::Complet => "Complet (tout le disque sauf dossiers protégés)",
            ScanMode::CustomFolder => "Dossier personnalisé",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileSuggestion {
    pub selected: bool,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub category: Category,
    pub subcategory: String,
    pub size_bytes: u64,
    pub reason: String,
    pub is_old_download: bool,
}

#[derive(Debug, Clone)]
pub struct ProjectSuggestion {
    pub selected: bool,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub name: String,
    pub project_type: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct FolderMergeSuggestion {
    pub selected: bool,
    pub source: PathBuf,
    pub target: PathBuf,
    pub canonical_name: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ScoreBreakdown {
    pub total: u8,
    pub isolated_penalty: u8,
    pub desktop_penalty: u8,
    pub project_penalty: u8,
    pub download_penalty: u8,
    pub merge_penalty: u8,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct CategoryStat {
    pub count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct AnalysisResult {
    pub root_label: String,
    pub mode: ScanMode,
    pub total_files_scanned: usize,
    pub total_dirs_scanned: usize,
    pub total_bytes_scanned: u64,
    pub protected_skipped: usize,
    pub category_stats: HashMap<Category, CategoryStat>,
    pub isolated_files: Vec<FileSuggestion>,
    pub old_downloads: Vec<FileSuggestion>,
    pub project_suggestions: Vec<ProjectSuggestion>,
    pub folder_merges: Vec<FolderMergeSuggestion>,
    pub score: ScoreBreakdown,
    pub duration_secs: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub date: String,
    pub kind: String,
    pub source: String,
    pub destination: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub old_download_days: u64,
    pub use_subcategories: bool,
    pub include_code_in_sort: bool,
    pub custom_excluded_dirs: Vec<String>,
    pub custom_target_root: Option<String>,
    #[serde(default)]
    pub update_manifest_url: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            old_download_days: 30,
            use_subcategories: true,
            include_code_in_sort: false,
            custom_excluded_dirs: vec![],
            custom_target_root: None,
            update_manifest_url: "https://api.github.com/repos/angelus57600-del/OrdoDisk/releases/latest".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OrgReport {
    pub files_moved: usize,
    pub downloads_moved: usize,
    pub projects_moved: usize,
    pub merges_done: usize,
    pub failed: usize,
    pub bytes_moved: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DriveInfo {
    pub letter: String,
    pub volume_name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

impl DriveInfo {
    pub fn display_name(&self) -> String {
        if self.volume_name.is_empty() {
            format!("{} (Disque local)", self.letter)
        } else {
            format!("{} ({})", self.letter, self.volume_name)
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} To", b / TB)
    } else if b >= GB {
        format!("{:.2} Go", b / GB)
    } else if b >= MB {
        format!("{:.1} Mo", b / MB)
    } else if b >= KB {
        format!("{:.0} Ko", b / KB)
    } else {
        format!("{} o", bytes)
    }
}
