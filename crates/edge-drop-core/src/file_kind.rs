//! File kind by extension: the pure, dependency-free classification used for
//! card icons, labels and drag art.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Pdf,
    Word,
    Excel,
    Powerpoint,
    Archive,
    Text,
    Code,
    Audio,
    Video,
    Image,
    Executable,
    Folder,
    File,
}

impl FileKind {
    pub fn key(self) -> &'static str {
        match self {
            FileKind::Pdf => "pdf",
            FileKind::Word => "word",
            FileKind::Excel => "excel",
            FileKind::Powerpoint => "powerpoint",
            FileKind::Archive => "archive",
            FileKind::Text => "text",
            FileKind::Code => "code",
            FileKind::Audio => "audio",
            FileKind::Video => "video",
            FileKind::Image => "image",
            FileKind::Executable => "executable",
            FileKind::Folder => "folder",
            FileKind::File => "file",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FileKind::Pdf => "PDF",
            FileKind::Word => "Word",
            FileKind::Excel => "Excel",
            FileKind::Powerpoint => "Slides",
            FileKind::Archive => "Archive",
            FileKind::Text => "Text",
            FileKind::Code => "Code",
            FileKind::Audio => "Audio",
            FileKind::Video => "Video",
            FileKind::Image => "Image",
            FileKind::Executable => "Installer",
            FileKind::Folder => "Folder",
            FileKind::File => "File",
        }
    }

    /// Accent color used for the file badge.
    pub fn color(self) -> [u8; 3] {
        match self {
            FileKind::Pdf => [0xEF, 0x44, 0x44],
            FileKind::Word => [0x3B, 0x9C, 0xFF],
            FileKind::Excel => [0x10, 0xB9, 0x81],
            FileKind::Powerpoint => [0xFF, 0x6B, 0x35],
            FileKind::Archive => [0xF5, 0x9E, 0x0B],
            FileKind::Text => [0x94, 0xA3, 0xB8],
            FileKind::Code => [0x81, 0x8C, 0xF8],
            FileKind::Audio => [0xF4, 0x3F, 0x5E],
            FileKind::Video => [0xA8, 0x55, 0xF7],
            FileKind::Image => [0x06, 0xB6, 0xD4],
            FileKind::Executable => [0xF5, 0x9E, 0x0B],
            FileKind::Folder => [0xFF, 0xDA, 0x44],
            FileKind::File => [0xCB, 0xD5, 0xE1],
        }
    }

    /// Translation key under `fileKinds.*`.
    pub fn label_key(self) -> &'static str {
        match self {
            FileKind::Pdf => "fileKinds.pdf",
            FileKind::Word => "fileKinds.word",
            FileKind::Excel => "fileKinds.excel",
            FileKind::Powerpoint => "fileKinds.powerpoint",
            FileKind::Archive => "fileKinds.archive",
            FileKind::Text => "fileKinds.text",
            FileKind::Code => "fileKinds.code",
            FileKind::Audio => "fileKinds.audio",
            FileKind::Video => "fileKinds.video",
            FileKind::Image => "fileKinds.image",
            FileKind::Executable => "fileKinds.executable",
            FileKind::Folder => "fileKinds.folder",
            FileKind::File => "fileKinds.file",
        }
    }

    pub fn badge_key(self) -> &'static str {
        match self {
            FileKind::Pdf => "badge.pdf",
            FileKind::Word => "badge.word",
            FileKind::Excel => "badge.excel",
            FileKind::Powerpoint => "badge.powerpoint",
            FileKind::Archive => "badge.archive",
            FileKind::Text => "badge.text",
            FileKind::Code => "badge.code",
            FileKind::Audio => "badge.audio",
            FileKind::Video => "badge.video",
            FileKind::Image => "badge.image",
            FileKind::Executable => "badge.executable",
            FileKind::Folder => "badge.folder",
            FileKind::File => "badge.file",
        }
    }
}

/// Lowercase extension (no dot) of a path or file name.
pub fn ext_of(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot + 1 < name.len() => name[dot + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// Classify an extension into a [`FileKind`].
pub fn kind_for_ext(ext: &str) -> FileKind {
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => FileKind::Pdf,
        "doc" | "docx" | "docm" | "odt" | "rtf" | "pages" => FileKind::Word,
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" | "numbers" => FileKind::Excel,
        "ppt" | "pptx" | "pptm" | "odp" | "key" => FileKind::Powerpoint,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" => FileKind::Archive,
        "txt" | "md" | "markdown" | "log" | "rtf2" => FileKind::Text,
        "js" | "ts" | "jsx" | "tsx" | "json" | "html" | "css" | "scss" | "py" | "java" | "c"
        | "cpp" | "cs" | "go" | "rs" | "rb" | "php" | "sh" | "yml" | "yaml" | "xml" | "sql"
        | "vue" | "svelte" => FileKind::Code,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" => FileKind::Audio,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" => FileKind::Video,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "ico" | "tif"
        | "tiff" | "jfif" | "pjpeg" | "pjp" => FileKind::Image,
        "exe" | "msi" | "bat" | "cmd" | "ps1" | "apk" | "app" | "dll" | "dmg" | "pkg" | "deb"
        | "rpm" | "appx" | "msix" | "appinstaller" => FileKind::Executable,
        _ => FileKind::File,
    }
}

pub fn file_kind_of(path: &str, is_directory: bool) -> FileKind {
    if is_directory {
        FileKind::Folder
    } else {
        kind_for_ext(&ext_of(path))
    }
}

/// True when the path has an image extension.
pub fn is_image_path(path: &str) -> bool {
    matches!(
        ext_of(path).as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "bmp"
            | "svg"
            | "avif"
            | "ico"
            | "tif"
            | "tiff"
            | "jfif"
            | "pjpeg"
            | "pjp"
    )
}

/// Extract the file name from a path (either separator).
pub fn basename(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    normalized
        .split('/')
        .rfind(|p| !p.is_empty())
        .unwrap_or(path)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_common_extensions() {
        assert_eq!(file_kind_of("report.pdf", false), FileKind::Pdf);
        assert_eq!(
            file_kind_of("C:\\Users\\me\\notes.MD", false),
            FileKind::Text
        );
        assert_eq!(file_kind_of("photo.jpeg", false), FileKind::Image);
        assert_eq!(file_kind_of("main.rs", false), FileKind::Code);
        assert_eq!(file_kind_of("setup.exe", false), FileKind::Executable);
        assert_eq!(file_kind_of("Downloads", true), FileKind::Folder);
        assert_eq!(file_kind_of("archive.unknown", false), FileKind::File);
        assert_eq!(basename("C:\\Users\\me\\report.pdf"), "report.pdf");
        assert_eq!(basename("/home/me/photo.png"), "photo.png");
        assert!(is_image_path("a/b/c.PNG"));
        assert!(!is_image_path("a/b/c.pdf"));
    }
}
