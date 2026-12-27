//! Composing an app repository from the templates (plan section 7, decision
//! 0038): the backend template's files at the root, and the chosen frontend
//! template in `frontend/`. The manifest gets the app's name and `web.kind`;
//! the SDK dependency becomes a git dependency pinned to the platform
//! commit the templates came from.

use std::path::{Path, PathBuf};

use shipsure_github::File;

/// Folders and files never copied into an app repository: build output,
/// installed packages and local state. The backend lockfile is copied, with
/// the SDK pinned like `Cargo.toml`: without it every sandbox resolved the
/// versions afresh and compiled all 78 crates instead of using the image's
/// cache (2026-12-27).
const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".next",
    "dist",
    ".platform-local",
    ".git",
];
const SKIP_FILES: &[&str] = &[".DS_Store", "tsconfig.tsbuildinfo", "next-env.d.ts"];
/// Largest template file (the lockfiles are the biggest).
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Why templates could not be read or composed.
#[derive(Debug, thiserror::Error)]
pub enum TemplateError {
    /// A template folder could not be read.
    #[error("cannot read the templates: {0}")]
    Read(String),
    /// A file the composition must change is missing or unexpected.
    #[error("template file {0} is not as expected")]
    Shape(&'static str),
}

/// The three templates, read once at start-up.
#[derive(Debug, Clone)]
pub struct Templates {
    backend: Vec<File>,
    static_frontend: Vec<File>,
    server_frontend: Vec<File>,
}

/// What to build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSpec {
    /// The project's display name.
    pub name: String,
    /// Its slug: the manifest's `app`.
    pub slug: String,
    /// `static` or `server`.
    pub web_kind: String,
    /// The platform commit the templates came from, or `unknown`.
    pub template_commit: String,
}

fn read_tree(root: &Path) -> Result<Vec<File>, TemplateError> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<File>) -> Result<(), TemplateError> {
        let read = |e: std::io::Error| TemplateError::Read(format!("{}: {e}", dir.display()));
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .map_err(read)?
            .collect::<Result<_, _>>()
            .map_err(read)?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().map_err(read)?;
            if kind.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) {
                    walk(root, &path, out)?;
                }
                continue;
            }
            if !kind.is_file() {
                continue; // no symlinks into an app repository
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| TemplateError::Read(path.display().to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            if SKIP_FILES.contains(&relative.as_str()) || SKIP_FILES.contains(&name.as_str()) {
                continue;
            }
            if entry.metadata().map_err(read)?.len() > MAX_FILE_BYTES {
                return Err(TemplateError::Read(format!("{relative} is too large")));
            }
            out.push(File {
                path: relative,
                bytes: std::fs::read(&path).map_err(read)?,
            });
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    if out.is_empty() {
        return Err(TemplateError::Read(format!("{} is empty", root.display())));
    }
    Ok(out)
}

/// A full git commit id.
fn is_commit(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Give the lockfile's SDK entry the git source the repository's
/// `Cargo.toml` names, so `cargo build --locked` accepts it. Without a commit
/// (the SDK follows `main`) the entry stays as it is; the first build then
/// pins it.
fn pin_sdk_in_lock(file: &mut File, commit: &str) -> Result<(), TemplateError> {
    const WHAT: &str = "backend/Cargo.lock";
    let text = std::str::from_utf8(&file.bytes).map_err(|_| TemplateError::Shape(WHAT))?;
    let entry = "name = \"shipsure-sdk\"\nversion = \"";
    if text.matches(entry).count() != 1 {
        return Err(TemplateError::Shape(WHAT));
    }
    let start = text.find(entry).ok_or(TemplateError::Shape(WHAT))?;
    let version_end = text[start + entry.len()..]
        .find('\n')
        .map(|i| start + entry.len() + i + 1)
        .ok_or(TemplateError::Shape(WHAT))?;
    if text[version_end..].starts_with("source = ") {
        return Err(TemplateError::Shape(WHAT));
    }
    let source =
        format!("source = \"git+https://github.com/shipsures/shipsure?rev={commit}#{commit}\"\n");
    let mut out = String::with_capacity(text.len() + source.len());
    out.push_str(&text[..version_end]);
    out.push_str(&source);
    out.push_str(&text[version_end..]);
    file.bytes = out.into_bytes();
    Ok(())
}

fn replace_once(
    file: &mut File,
    from: &str,
    to: &str,
    what: &'static str,
) -> Result<(), TemplateError> {
    let text = std::str::from_utf8(&file.bytes).map_err(|_| TemplateError::Shape(what))?;
    if text.matches(from).count() != 1 {
        return Err(TemplateError::Shape(what));
    }
    file.bytes = text.replacen(from, to, 1).into_bytes();
    Ok(())
}

impl Templates {
    /// Read the templates from `dir` (`templates/` in this repository,
    /// `/usr/share/shipsure/templates` in the worker image).
    ///
    /// # Errors
    /// [`TemplateError::Read`] if a template is missing or unreadable.
    pub fn load(dir: &Path) -> Result<Self, TemplateError> {
        let at = |name: &str| -> PathBuf { dir.join(name) };
        Ok(Self {
            backend: read_tree(&at("backend-rust-actix"))?,
            static_frontend: read_tree(&at("frontend-react-static"))?,
            server_frontend: read_tree(&at("frontend-nextjs"))?,
        })
    }

    /// The files of an app repository for `spec`.
    ///
    /// # Errors
    /// [`TemplateError::Shape`] if a file the composition changes is not as
    /// expected, so a template change cannot silently produce a broken app.
    pub fn compose(&self, spec: &AppSpec) -> Result<Vec<File>, TemplateError> {
        let frontend = match spec.web_kind.as_str() {
            "static" => &self.static_frontend,
            "server" => &self.server_frontend,
            _ => return Err(TemplateError::Shape("web.kind")),
        };
        let mut files = self.backend.clone();
        for file in &mut files {
            match file.path.as_str() {
                "platform.yaml" => {
                    replace_once(
                        file,
                        "app: my-app\n",
                        &format!("app: {}\n", spec.slug),
                        "platform.yaml",
                    )?;
                    replace_once(
                        file,
                        "  kind: static\n",
                        &format!("  kind: {}\n", spec.web_kind),
                        "platform.yaml",
                    )?;
                }
                "README.md" => {
                    let title = spec.name.replace(['\r', '\n'], " ");
                    replace_once(file, "# my-app\n", &format!("# {title}\n"), "README.md")?;
                }
                "backend/Cargo.lock" if is_commit(&spec.template_commit) => {
                    pin_sdk_in_lock(file, &spec.template_commit)?;
                }
                "backend/Cargo.toml" => {
                    let pin = if is_commit(&spec.template_commit) {
                        format!("rev = \"{}\"", spec.template_commit)
                    } else {
                        "branch = \"main\"".to_owned()
                    };
                    replace_once(
                        file,
                        "shipsure-sdk = { path = \"../../../packages/sdk-rust\" }",
                        &format!(
                            "shipsure-sdk = {{ git = \"https://github.com/shipsures/shipsure\", {pin} }}"
                        ),
                        "backend/Cargo.toml",
                    )?;
                }
                _ => {}
            }
        }
        files.extend(frontend.iter().map(|f| File {
            path: format!("frontend/{}", f.path),
            bytes: f.bytes.clone(),
        }));
        Ok(files)
    }
}

/// The repository name for a project: its slug and the last eight characters
/// of its id, so two workspaces' "shop" projects never collide.
#[must_use]
pub fn repository_name(slug: &str, project_id: &str) -> String {
    let suffix: String = project_id
        .chars()
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{slug}-{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn templates() -> Templates {
        Templates::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates"))
            .expect("templates")
    }

    fn spec(kind: &str, commit: &str) -> AppSpec {
        AppSpec {
            name: "Café Åre".to_owned(),
            slug: "cafe-are".to_owned(),
            web_kind: kind.to_owned(),
            template_commit: commit.to_owned(),
        }
    }

    fn text<'a>(files: &'a [File], path: &str) -> &'a str {
        let f = files
            .iter()
            .find(|f| f.path == path)
            .unwrap_or_else(|| panic!("{path} missing"));
        std::str::from_utf8(&f.bytes).expect("utf8")
    }

    #[test]
    fn a_static_app_gets_the_backend_and_the_static_frontend() {
        let commit = "a".repeat(40);
        let files = templates()
            .compose(&spec("static", &commit))
            .expect("compose");
        let manifest = text(&files, "platform.yaml");
        assert!(manifest.contains("app: cafe-are\n") && manifest.contains("  kind: static\n"));
        assert!(text(&files, "README.md").starts_with("# Café Åre\n"));
        assert!(text(&files, "backend/Cargo.toml").contains(&format!(
            "shipsure-sdk = {{ git = \"https://github.com/shipsures/shipsure\", rev = \"{commit}\" }}"
        )));
        for path in [
            "AGENTS.md",
            ".platform/protected-paths.yaml",
            "Dockerfile",
            "backend/src/modules/auth/mod.rs",
            "frontend/vite.config.ts",
            "frontend/pnpm-lock.yaml",
        ] {
            assert!(files.iter().any(|f| f.path == path), "{path}");
        }
        assert!(
            !files.iter().any(|f| f.path.starts_with("frontend/app/")),
            "no Next.js files"
        );
        for f in &files {
            for skipped in [
                "/target/",
                "node_modules/",
                "/.next/",
                "/dist/",
                ".platform-local",
            ] {
                assert!(!format!("/{}", f.path).contains(skipped), "{}", f.path);
            }
        }
        // The lockfile comes along, with the SDK pinned to the same commit.
        let lock = text(&files, "backend/Cargo.lock");
        assert_eq!(
            lock.matches(&format!(
                "name = \"shipsure-sdk\"\nversion = \"0.1.0\"\nsource = \"git+https://github.com/shipsures/shipsure?rev={commit}#{commit}\"\n"
            ))
            .count(),
            1
        );
    }

    #[test]
    fn a_server_app_gets_the_nextjs_frontend_and_an_unknown_commit_follows_main() {
        let files = templates()
            .compose(&spec("server", "unknown"))
            .expect("compose");
        assert!(text(&files, "platform.yaml").contains("  kind: server\n"));
        assert!(files.iter().any(|f| f.path == "frontend/lib/session.ts"));
        assert!(files.iter().any(|f| f.path == "frontend/Dockerfile"));
        assert!(text(&files, "backend/Cargo.toml").contains("branch = \"main\""));
        // Following main, the lockfile's SDK entry is left for the first build.
        assert!(!text(&files, "backend/Cargo.lock").contains("shipsures/shipsure?"));
        assert!(templates().compose(&spec("mobile", "unknown")).is_err());
    }

    #[test]
    fn a_changed_template_is_caught_rather_than_composed_wrong() {
        let mut t = templates();
        for f in &mut t.backend {
            if f.path == "platform.yaml" {
                f.bytes = b"version: 1\napp: other\n".to_vec();
            }
        }
        assert!(matches!(
            t.compose(&spec("static", "unknown")),
            Err(TemplateError::Shape("platform.yaml"))
        ));
        assert!(Templates::load(Path::new("/nonexistent")).is_err());
    }

    #[test]
    fn repository_names_combine_slug_and_id() {
        assert_eq!(
            repository_name("shop", "prj_01h9z8x7w6v5t4s3r2q1p0n9m8"),
            "shop-q1p0n9m8"
        );
    }
}
