//! Which highlight.js grammar a code fence language maps to.
//!
//! highlight.js itself runs in the page. The "common" bundle (≈37 languages)
//! is inlined whenever a document has highlightable code; the extra grammars
//! below are inlined only when a document uses them.

/// Languages (and aliases) shipped in highlight.js' common bundle.
const COMMON: &[&str] = &[
    "bash",
    "sh",
    "zsh",
    "c",
    "h",
    "cpp",
    "cc",
    "c++",
    "h++",
    "hpp",
    "hh",
    "hxx",
    "cxx",
    "csharp",
    "cs",
    "c#",
    "css",
    "diff",
    "patch",
    "go",
    "golang",
    "graphql",
    "gql",
    "ini",
    "toml",
    "java",
    "jsp",
    "javascript",
    "js",
    "jsx",
    "mjs",
    "cjs",
    "json",
    "kotlin",
    "kt",
    "kts",
    "less",
    "lua",
    "makefile",
    "mk",
    "mak",
    "make",
    "markdown",
    "md",
    "mkdown",
    "mkd",
    "objectivec",
    "mm",
    "objc",
    "obj-c",
    "obj-c++",
    "objective-c++",
    "perl",
    "pl",
    "pm",
    "php",
    "php-template",
    "python",
    "py",
    "gyp",
    "ipython",
    "python-repl",
    "pycon",
    "r",
    "ruby",
    "rb",
    "gemspec",
    "podspec",
    "thor",
    "irb",
    "rust",
    "rs",
    "scss",
    "shell",
    "console",
    "shellsession",
    "sql",
    "swift",
    "typescript",
    "ts",
    "tsx",
    "mts",
    "cts",
    "vbnet",
    "vb",
    "wasm",
    "xml",
    "html",
    "xhtml",
    "rss",
    "atom",
    "xjb",
    "xsd",
    "xsl",
    "plist",
    "wsf",
    "svg",
    "yaml",
    "yml",
];

/// Aliases we resolve ourselves, to a common-bundle language.
const COMMON_ALIASES: &[(&str, &str)] = &[
    ("jsonc", "json"),
    ("json5", "json"),
    ("vue", "xml"),
    ("svelte", "xml"),
    ("htm", "xml"),
    ("zshrc", "bash"),
    ("bashrc", "bash"),
    ("shell-session", "shell"),
    ("ps1con", "shell"),
    ("cmakelists", "cmake"),
    ("objective-c", "objectivec"),
    ("c++20", "cpp"),
    ("cuda", "cpp"),
    ("cu", "cpp"),
    ("hlsl", "cpp"),
    ("csv", "plaintext"),
];

/// Extra grammars shipped in `vendor/highlight/languages`, with every name
/// that should select them.
const EXTRA: &[(&str, &[&str])] = &[
    ("ada", &["ada"]),
    ("apache", &["apache", "apacheconf", "htaccess"]),
    ("arduino", &["arduino", "ino"]),
    ("armasm", &["armasm", "arm", "arm64", "aarch64", "thumb"]),
    ("autohotkey", &["autohotkey", "ahk"]),
    ("avrasm", &["avrasm", "avr"]),
    ("awk", &["awk", "gawk", "mawk", "nawk"]),
    ("clojure", &["clojure", "clj", "edn", "cljs", "cljc"]),
    ("cmake", &["cmake", "cmake.in"]),
    ("coffeescript", &["coffeescript", "coffee", "cson", "iced"]),
    ("crystal", &["crystal", "cr"]),
    ("d", &["d"]),
    ("dart", &["dart"]),
    (
        "delphi",
        &[
            "delphi",
            "dpr",
            "dfm",
            "pas",
            "pascal",
            "freepascal",
            "lazarus",
            "lpr",
            "lfm",
        ],
    ),
    ("dockerfile", &["dockerfile", "docker", "containerfile"]),
    ("dos", &["dos", "bat", "batch", "cmd", "winbatch"]),
    ("dts", &["dts", "dtsi", "devicetree"]),
    ("elixir", &["elixir", "ex", "exs"]),
    ("elm", &["elm"]),
    ("erlang", &["erlang", "erl"]),
    ("fortran", &["fortran", "f90", "f95", "f03", "f08", "for"]),
    ("fsharp", &["fsharp", "fs", "f#", "fsx", "fsi"]),
    ("glsl", &["glsl", "vert", "frag", "shader"]),
    ("gradle", &["gradle"]),
    ("groovy", &["groovy", "jenkinsfile"]),
    ("haskell", &["haskell", "hs", "lhs"]),
    ("http", &["http", "https"]),
    ("julia", &["julia", "jl"]),
    ("latex", &["latex", "tex", "sty", "cls"]),
    ("lisp", &["lisp", "elisp", "emacs-lisp", "common-lisp", "cl", "el"]),
    ("llvm", &["llvm", "ll", "llvm-ir"]),
    ("matlab", &["matlab", "octave"]),
    ("mipsasm", &["mipsasm", "mips"]),
    ("nginx", &["nginx", "nginxconf"]),
    ("nim", &["nim", "nimrod"]),
    ("nix", &["nix", "nixos"]),
    ("ocaml", &["ocaml", "ml", "mli"]),
    ("pgsql", &["pgsql", "postgres", "postgresql", "plpgsql"]),
    ("powershell", &["powershell", "pwsh", "ps", "ps1", "psm1", "psd1"]),
    ("prolog", &["prolog"]),
    ("properties", &["properties"]),
    ("protobuf", &["protobuf", "proto"]),
    ("qml", &["qml", "qt"]),
    ("scala", &["scala", "sbt", "sc"]),
    ("scheme", &["scheme", "scm", "racket", "rkt"]),
    ("scilab", &["scilab", "sci"]),
    ("sml", &["sml"]),
    ("tcl", &["tcl", "tk", "sdc", "xdc"]),
    ("verilog", &["verilog", "v", "sv", "svh", "systemverilog", "vh"]),
    ("vhdl", &["vhdl", "vhd"]),
    ("vim", &["vim", "vimscript", "viml", "vimrc", "nvim"]),
    (
        "x86asm",
        &["x86asm", "asm", "nasm", "masm", "x86", "x64", "yasm", "gas", "s"],
    ),
];

/// Names that mean "no highlighting".
const PLAIN: &[&str] = &[
    "text",
    "txt",
    "plaintext",
    "plain",
    "none",
    "nohighlight",
    "output",
    "log",
    "raw",
];

/// The highlight.js language name to put in `class="language-…"`, or `None`
/// when the language cannot (or should not) be highlighted. `lang` must be lowercase.
pub fn canonical(lang: &str) -> Option<&str> {
    if lang.is_empty() || PLAIN.contains(&lang) {
        return None;
    }
    if let Some(&c) = COMMON.iter().find(|&&c| c == lang) {
        return Some(c);
    }
    if let Some(&(_, to)) = COMMON_ALIASES.iter().find(|(from, _)| *from == lang) {
        return if to == "plaintext" { None } else { Some(to) };
    }
    EXTRA
        .iter()
        .find(|(_, names)| names.contains(&lang))
        .map(|(name, _)| *name)
}

/// If `canonical` is an extra grammar (not in the common bundle), its file stem.
pub fn extra_grammar(canonical: &str) -> Option<&'static str> {
    EXTRA.iter().find(|(name, _)| *name == canonical).map(|(name, _)| *name)
}

/// All extra grammar names (for asset listings and tests).
pub fn extra_grammars() -> impl Iterator<Item = &'static str> {
    EXTRA.iter().map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_aliases() {
        assert_eq!(canonical("rust"), Some("rust"));
        assert_eq!(canonical("js"), Some("js"));
        assert_eq!(canonical("jsonc"), Some("json"));
        assert_eq!(canonical("sv"), Some("verilog"));
        assert_eq!(canonical("asm"), Some("x86asm"));
        assert_eq!(canonical("ps1"), Some("powershell"));
        assert_eq!(canonical("text"), None);
        assert_eq!(canonical("mermaid"), None);
        assert_eq!(extra_grammar("verilog"), Some("verilog"));
        assert_eq!(extra_grammar("rust"), None);
    }

    #[test]
    fn every_extra_grammar_is_vendored() {
        for name in extra_grammars() {
            assert!(
                crate::assets::hljs_language(name).is_some(),
                "missing vendored grammar {name}"
            );
        }
    }
}
