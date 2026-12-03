use std::fs;
use std::path::{Path, PathBuf};

const SYSTEM_BLACKLIST: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    "system volume information",
    "$recycle.bin",
    "recovery",
    "boot",
    "perflogs",
    "msocache",
    "windowsapps",
    "winsxs",
    "system32",
    "syswow64",
    "drivers",
    "inf",
    "assembly",
    "windows.old",
    "windows10upgrade",
    "intel",
    "amd",
    "nvidia",
    "nvidia corporation",
    "dell",
    "hp",
    "lenovo",
    "asus",
    "public",
    "node_modules",
    ".git",
    ".svn",
    "__pycache__",
    "proc",
    "sys",
    "dev",
    "usr",
    "sbin",
    "etc",
    "var",
    "system",
    "library",
];

const GAME_BLACKLIST: &[&str] = &[
    "steam",
    "steamapps",
    "steamlibrary",
    "epic games",
    "epicgames",
    "origin",
    "ea games",
    "ea desktop",
    "ubisoft",
    "ubisoft game launcher",
    "gog galaxy",
    "gog games",
    "battle.net",
    "blizzard entertainment",
    "riot games",
    "league of legends",
    "minecraft",
    ".minecraft",
    "xbox",
    "xbox games",
];

const SOFTWARE_BLACKLIST: &[&str] = &[
    "adobe",
    "autodesk",
    "unity",
    "unreal engine",
    "unrealengine",
    "jetbrains",
    "microsoft office",
    "office",
    "visual studio",
    "vmware",
    "virtualbox",
    "docker",
    "obs studio",
    "obs-studio",
    "blender foundation",
    "blender",
    "nodejs",
    "python",
    "java",
    "jdk",
    "jre",
];

const SYSTEM_EXTENSIONS: &[&str] = &[
    "mui", "mum", "cat", "manifest", "dll", "sys", "drv", "ocx", "cpl", "msc",
    "msp", "mst", "lnk", "tmp",
];

const SYSTEM_FILES: &[&str] = &[
    "desktop.ini",
    "thumbs.db",
    "ntuser.dat",
    "ntuser.ini",
    "pagefile.sys",
    "swapfile.sys",
    "hiberfil.sys",
    "bootmgr",
    "bootnxt",
    "autorun.inf",
];

const PROJECT_MARKERS: &[&str] = &[
    ".git",
    ".gitignore",
    ".gitmodules",
    "package.json",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "requirements.txt",
    "setup.py",
    "setup.cfg",
    "pyproject.toml",
    "pipfile",
    "makefile",
    "cmakelists.txt",
    "cargo.toml",
    "cargo.lock",
    "go.mod",
    "go.sum",
    "pom.xml",
    "build.gradle",
    "gradlew",
    "composer.json",
    "dockerfile",
    "docker-compose.yml",
    "docker-compose.yaml",
    ".env",
    "tsconfig.json",
    ".idea",
    ".vscode",
    ".vs",
];

const CODE_EXTENSIONS: &[&str] = &[
    "py", "cpp", "c", "cs", "java", "js", "ts", "jsx", "tsx", "go", "rs",
    "swift", "kt", "php", "rb", "lua", "h", "hpp", "asm",
];

pub fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub fn known_user_folder_names() -> &'static [&'static str] {
    &[
        "desktop",
        "bureau",
        "downloads",
        "téléchargements",
        "documents",
        "pictures",
        "images",
        "videos",
        "vidéos",
        "music",
        "musique",
        "onedrive",
        "saved games",
        "contacts",
        "favorites",
        "links",
        "searches",
    ]
}

pub fn is_known_user_folder(path: &Path) -> bool {
    let Some(home) = user_home_dir() else {
        return false;
    };
    let low_path = path.to_string_lossy().to_lowercase();
    for name in known_user_folder_names() {
        let candidate = home.join(name).to_string_lossy().to_lowercase();
        if low_path == candidate {
            return true;
        }
    }
    false
}

pub fn is_system_or_protected_path(path: &Path, custom_excluded: &[String]) -> bool {
    for comp in path.components() {
        let s = comp.as_os_str().to_string_lossy().to_lowercase();
        if s.starts_with('$') {
            return true;
        }
        if SYSTEM_BLACKLIST.contains(&s.as_str())
            || GAME_BLACKLIST.contains(&s.as_str())
            || SOFTWARE_BLACKLIST.contains(&s.as_str())
        {
            return true;
        }
        if custom_excluded
            .iter()
            .any(|ex| !ex.trim().is_empty() && ex.trim().eq_ignore_ascii_case(&s))
        {
            return true;
        }
    }
    false
}

pub fn is_safe_to_move_file(path: &Path, custom_excluded: &[String]) -> Result<(), String> {
    if is_system_or_protected_path(path, custom_excluded) {
        return Err("Chemin système ou logiciel protégé".to_string());
    }
    let name_low = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    if SYSTEM_FILES.contains(&name_low.as_str()) {
        return Err("Fichier système critique".to_string());
    }
    let ext_low = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if SYSTEM_EXTENSIONS.contains(&ext_low.as_str()) {
        return Err(format!("Extension système protégée (.{})", ext_low));
    }
    if let Some(parent) = path.parent() {
        if is_software_folder(parent) {
            return Err("Dossier d'application ou jeu détecté".to_string());
        }
    }
    Ok(())
}

/// Détecte un logiciel portable ou dossier applicatif (ex: .exe + .dll/data, ou 2+ .exe).
pub fn is_software_folder(folder: &Path) -> bool {
    let dir_name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    if GAME_BLACKLIST.contains(&dir_name.as_str())
        || SOFTWARE_BLACKLIST.contains(&dir_name.as_str())
        || SYSTEM_BLACKLIST.contains(&dir_name.as_str())
    {
        return true;
    }

    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };

    let mut exe_count = 0usize;
    let mut has_dll_or_so = false;
    let mut has_app_subdirs = false;

    for entry in entries.flatten().take(120) {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if entry.path().is_dir() {
            if matches!(
                name.as_str(),
                "bin" | "lib" | "libs" | "resources" | "locales" | "platforms" | "plugins"
            ) {
                has_app_subdirs = true;
            }
            continue;
        }
        if name.ends_with(".exe") {
            exe_count += 1;
        } else if name.ends_with(".dll") || name.ends_with(".sys") || name.ends_with(".pak") {
            has_dll_or_so = true;
        }
    }

    (exe_count >= 1 && (has_dll_or_so || has_app_subdirs)) || exe_count >= 2
}

/// Détecte un dossier projet (dépôt Git, Rust, Node, Python, C++, etc.).
/// Retourne Some("Type de projet") si c'est un vrai projet (jamais un dossier utilisateur connu).
pub fn detect_project_folder(folder: &Path) -> Option<String> {
    if is_known_user_folder(folder) {
        return None;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return None;
    };

    let mut markers: Vec<String> = Vec::new();
    let mut code_files = 0usize;

    for entry in entries.flatten().take(150) {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if PROJECT_MARKERS.contains(&name.as_str()) {
            markers.push(name.clone());
        } else if name.ends_with(".sln") || name.ends_with(".csproj") || name.ends_with(".vcxproj") {
            markers.push(name.clone());
        }
        if entry.path().is_file() {
            if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
                if CODE_EXTENSIONS.contains(&ext.to_lowercase().as_str()) {
                    code_files += 1;
                }
            }
        }
    }

    if markers.iter().any(|m| m == ".git") {
        return Some("Dépôt Git".to_string());
    }
    if markers.iter().any(|m| m == "cargo.toml") {
        return Some("Projet Rust".to_string());
    }
    if markers.iter().any(|m| m == "package.json") {
        return Some("Projet Node / JS".to_string());
    }
    if markers
        .iter()
        .any(|m| matches!(m.as_str(), "pyproject.toml" | "requirements.txt" | "setup.py"))
    {
        return Some("Projet Python".to_string());
    }
    if markers
        .iter()
        .any(|m| m.ends_with(".sln") || m == "cmakelists.txt" || m == "makefile")
    {
        return Some("Projet C / C++ / .NET".to_string());
    }
    if !markers.is_empty() && code_files >= 2 {
        return Some("Projet Code".to_string());
    }
    if code_files >= 5 {
        return Some("Dossier de code".to_string());
    }
    None
}
