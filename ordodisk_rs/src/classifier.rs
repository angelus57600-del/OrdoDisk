use crate::model::Category;
use std::path::Path;

pub fn classify_extension(ext_lower: &str) -> Option<Category> {
    match ext_lower {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tiff" | "tif" | "webp" | "svg"
        | "ico" | "raw" | "heic" | "heif" | "cr2" | "nef" | "arw" | "dng" | "psd"
        | "ai" | "xcf" | "avif" => Some(Category::Images),

        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpeg"
        | "mpg" | "3gp" | "ts" | "vob" | "ogv" | "rmvb" | "divx" => Some(Category::Videos),

        "mp3" | "wav" | "flac" | "aac" | "ogg" | "wma" | "m4a" | "opus" | "aiff"
        | "alac" | "mid" | "midi" | "ape" | "dsf" => Some(Category::Music),

        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "odt"
        | "ods" | "odp" | "rtf" | "csv" | "md" | "epub" | "mobi" | "djvu"
        | "pages" | "numbers" | "key" | "html" | "htm" => Some(Category::Documents),

        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "cab"
        | "tgz" | "lzma" | "zst" | "lz4" | "lz" => Some(Category::Archives),

        "exe" | "msi" | "appx" | "msix" => Some(Category::Logiciels),

        "py" | "js" | "ts" | "jsx" | "tsx" | "css" | "java" | "cpp" | "c"
        | "cs" | "php" | "rb" | "go" | "rs" | "swift" | "kt" | "lua" | "r"
        | "scala" | "h" | "hpp" | "xml" | "json" | "yaml" | "yml" | "toml"
        | "ini" | "cfg" | "sh" | "bat" | "ps1" => Some(Category::Code),

        _ => None,
    }
}

pub fn detect_subcategory(category: Category, filename: &str) -> String {
    let low = filename.to_lowercase();
    match category {
        Category::Images => {
            if contains_any(
                &low,
                &["screenshot", "capture", "screen_shot", "snip", "printscreen", "ecran", "écran"],
            ) {
                "Captures d'écran".to_string()
            } else if contains_any(
                &low,
                &["wallpaper", "fond_d", "background", "bg_"],
            ) {
                "Fonds d'écran".to_string()
            } else if contains_any(
                &low,
                &[
                    "midjourney", "dalle", "stable", "flux", "comfyui",
                    "automatic1111", "ai_gen", "generated", "leonardo", "firefly",
                ],
            ) {
                "Images IA".to_string()
            } else if contains_any(
                &low,
                &["artwork", "drawing", "sketch", "illustration", "concept", "render"],
            ) {
                "Illustrations".to_string()
            } else {
                "Photos".to_string()
            }
        }
        Category::Documents => {
            if contains_any(
                &low,
                &[
                    "facture", "invoice", "contrat", "contract", "attestation",
                    "declaration", "fiscal", "impot", "tax", "assurance", "banque",
                ],
            ) {
                "Administratif".to_string()
            } else if contains_any(
                &low,
                &["ebook", "livre", "book", "roman", "novel", "manual", "guide", "tutorial"],
            ) {
                "Livres & Guides".to_string()
            } else if contains_any(&low, &["note", "todo", "memo", "draft", "brouillon"]) {
                "Notes".to_string()
            } else {
                "Général".to_string()
            }
        }
        Category::Videos => {
            if contains_any(&low, &["clip", "short", "tiktok", "reel", "highlight"]) {
                "Clips".to_string()
            } else if contains_any(
                &low,
                &["recording", "record", "obs", "capture", "replay", "gameplay", "stream"],
            ) {
                "Enregistrements".to_string()
            } else if contains_any(&low, &["movie", "film", "serie", "episode", "1080p", "720p", "bluray"]) {
                "Films & Séries".to_string()
            } else {
                "Vidéos".to_string()
            }
        }
        Category::Music => {
            if contains_any(&low, &["instrumental", "beat", "loop", "sample", "stem", "ost", "soundtrack"]) {
                "Instrumentaux".to_string()
            } else {
                "Audio".to_string()
            }
        }
        Category::Archives => "Archives".to_string(),
        Category::Logiciels => "Installateurs".to_string(),
        Category::Code => "Scripts & Code".to_string(),
    }
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

/// Associe les variantes de noms de dossiers à un nom canonique pour détecter les doublons à fusionner.
pub fn folder_alias_canonical(folder_name: &str) -> Option<(&'static str, Category)> {
    let low = folder_name.trim().to_lowercase();
    match low.as_str() {
        "image" | "images" | "photo" | "photos" | "pictures" | "pics" | "mes images" => {
            Some(("Images", Category::Images))
        }
        "video" | "videos" | "vidéo" | "vidéos" | "movies" | "films" | "mes vidéos" => {
            Some(("Videos", Category::Videos))
        }
        "music" | "musique" | "musiques" | "audio" | "songs" | "ma musique" => {
            Some(("Music", Category::Music))
        }
        "doc" | "docs" | "document" | "documents" | "mes documents" => {
            Some(("Documents", Category::Documents))
        }
        "archive" | "archives" | "zip" | "compressed" => Some(("Archives", Category::Archives)),
        _ => None,
    }
}

pub fn build_destination(
    target_root: &Path,
    category: Category,
    subcategory: &str,
    filename: &str,
    use_subcategories: bool,
) -> std::path::PathBuf {
    let base = target_root.join(category.folder_name());
    if use_subcategories && !subcategory.is_empty() && subcategory != category.label() && subcategory != "Général" {
        base.join(subcategory).join(filename)
    } else {
        base.join(filename)
    }
}
