//! File types from a file name: the syntax that the editor highlights, a
//! label for people, and the icon color in the file tree.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileType {
    /// Language name of the editor's highlighter; "text" has no colors.
    pub syntax: &'static str,
    pub label: &'static str,
    /// Icon color as 0xRRGGBB, dark theme then light theme.
    pub tint: Option<(u32, u32)>,
}

const fn kind(syntax: &'static str, label: &'static str, tint: Option<(u32, u32)>) -> FileType {
    FileType { syntax, label, tint }
}

const ORANGE: Option<(u32, u32)> = Some((0xe8956a, 0xb4532a));
const YELLOW: Option<(u32, u32)> = Some((0xe7cd6a, 0x8f7400));
const BLUE: Option<(u32, u32)> = Some((0x6fa8ff, 0x2a62c9));
const CYAN: Option<(u32, u32)> = Some((0x6bcbd3, 0x16808a));
const GREEN: Option<(u32, u32)> = Some((0x7bd39b, 0x1e7f52));
const PURPLE: Option<(u32, u32)> = Some((0xc89cf2, 0x7a3fb8));
const RED: Option<(u32, u32)> = Some((0xff8b87, 0xb93a3a));
const GRAY: Option<(u32, u32)> = Some((0x9aa5b5, 0x5f6878));

pub const PLAIN: FileType = kind("text", "Plain text", None);

pub fn file_type(path: &Path) -> FileType {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match name.as_str() {
        "makefile" | "gnumakefile" => return kind("make", "Makefile", ORANGE),
        "cmakelists.txt" => return kind("cmake", "CMake", GREEN),
        "cargo.lock" | "pipfile" => return kind("toml", "TOML", GRAY),
        "gemfile" | "rakefile" => return kind("ruby", "Ruby", RED),
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".envrc" => {
            return kind("bash", "Shell", GREEN)
        }
        _ => {}
    }
    let extension = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    match extension {
        "rs" => kind("rust", "Rust", ORANGE),
        "js" | "mjs" | "cjs" | "jsx" => kind("javascript", "JavaScript", YELLOW),
        "ts" | "mts" | "cts" => kind("typescript", "TypeScript", BLUE),
        "tsx" => kind("tsx", "TSX", BLUE),
        "json" | "jsonc" | "json5" => kind("json", "JSON", YELLOW),
        "md" | "mdx" | "markdown" => kind("markdown", "Markdown", CYAN),
        "toml" => kind("toml", "TOML", GRAY),
        "yml" | "yaml" => kind("yaml", "YAML", PURPLE),
        "py" | "pyi" => kind("python", "Python", BLUE),
        "go" => kind("go", "Go", CYAN),
        "c" | "h" => kind("c", "C", BLUE),
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => kind("cpp", "C++", BLUE),
        "cs" => kind("csharp", "C#", PURPLE),
        "java" => kind("java", "Java", RED),
        "scala" | "sc" => kind("scala", "Scala", RED),
        "swift" => kind("swift", "Swift", ORANGE),
        "rb" => kind("ruby", "Ruby", RED),
        "ex" | "exs" => kind("elixir", "Elixir", PURPLE),
        "erb" => kind("erb", "ERB", RED),
        "ejs" => kind("ejs", "EJS", YELLOW),
        "zig" => kind("zig", "Zig", ORANGE),
        "html" | "htm" => kind("html", "HTML", ORANGE),
        "css" | "scss" => kind("css", "CSS", BLUE),
        "sql" => kind("sql", "SQL", CYAN),
        "graphql" | "gql" => kind("graphql", "GraphQL", PURPLE),
        "proto" => kind("proto", "Protocol Buffers", GRAY),
        "sh" | "bash" | "zsh" => kind("bash", "Shell", GREEN),
        "mk" => kind("make", "Makefile", ORANGE),
        "cmake" => kind("cmake", "CMake", GREEN),
        "diff" | "patch" => kind("diff", "Diff", GREEN),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "svg" | "ico" => {
            kind("text", "Image", PURPLE)
        }
        "lock" => kind("text", "Lock file", GRAY),
        _ => PLAIN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_extensions_select_the_syntax() {
        for (path, syntax) in [
            ("src/main.rs", "rust"),
            ("web/App.TSX", "tsx"),
            ("Makefile", "make"),
            ("Cargo.lock", "toml"),
            ("docs/README.md", "markdown"),
            (".zshrc", "bash"),
            ("notes", "text"),
            ("archive.tar.gz", "text"),
        ] {
            assert_eq!(file_type(Path::new(path)).syntax, syntax, "{path}");
        }
    }
}
