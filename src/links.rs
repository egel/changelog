//! Repository hosting links: detect the remote URL and build compare URLs
//! for version headings, following the Keep a Changelog convention.

use crate::config::Config;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    GitHub,
    GitLab,
    Other,
}

#[derive(Debug, Clone)]
pub struct RepoInfo {
    /// Browsable repository URL, e.g. https://github.com/egel/dotfiles
    pub url: String,
    pub host: Host,
}

impl RepoInfo {
    /// Build from an explicit (config-provided) URL, inferring the host.
    pub fn from_url(url: &str) -> RepoInfo {
        let url = url.trim_end_matches('/');
        let host = if url.contains("github.com") {
            Host::GitHub
        } else if url.contains("gitlab") {
            Host::GitLab
        } else {
            Host::Other
        };
        RepoInfo {
            url: url.to_string(),
            host,
        }
    }

    /// Detect the repository from the `origin` remote.
    pub fn detect(repo_path: &Path) -> Option<RepoInfo> {
        let repo = git2::Repository::open(repo_path).ok()?;
        let remote = repo.find_remote("origin").ok()?;
        let url = remote.url()?;
        let url = normalize_remote(url)?;
        Some(RepoInfo::from_url(&url))
    }

    /// Resolve what to link against: config override first, then the origin
    /// remote. Returns `None` when links should not be generated.
    pub fn resolve(repo_path: &Path, config: &Config) -> Option<RepoInfo> {
        if config.links.enabled == Some(false) {
            return None;
        }
        if let Some(url) = config.links.repository.as_deref() {
            if !url.trim().is_empty() {
                return Some(RepoInfo::from_url(url));
            }
        }
        RepoInfo::detect(repo_path)
    }

    /// Compare URL between two refs; `prev: None` means the whole history
    /// leading up to `current`.
    pub fn compare_url(&self, prev: Option<&str>, current: &str) -> String {
        match self.host {
            Host::GitLab => match prev {
                Some(p) => format!("{}/-/compare/{}...{}", self.url, p, current),
                None => format!("{}/-/tags/{}", self.url, current),
            },
            _ => match prev {
                Some(p) => format!("{}/compare/{}...{}", self.url, p, current),
                None => format!("{}/commits/{}", self.url, current),
            },
        }
    }

    /// Compare URL for the in-development [Unreleased] section, from the
    /// latest tag (if any) up to HEAD.
    pub fn unreleased_url(&self, latest: Option<&str>) -> String {
        match latest {
            Some(tag) => match self.host {
                Host::GitLab => format!("{}/-/compare/{}...HEAD", self.url, tag),
                _ => format!("{}/compare/{}...HEAD", self.url, tag),
            },
            None => self.url.clone(),
        }
    }
}

/// Normalize a git remote URL to a browsable https URL.
fn normalize_remote(url: &str) -> Option<String> {
    let url = url.trim();
    let url = url.strip_suffix(".git").unwrap_or(url);
    if let Some(rest) = url.strip_prefix("git@") {
        // git@github.com:egel/dotfiles -> https://github.com/egel/dotfiles
        return Some(format!("https://{}", rest.replace(':', "/")));
    }
    if url.starts_with("https://") || url.starts_with("http://") {
        return Some(url.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_ssh_urls() {
        assert_eq!(
            normalize_remote("git@github.com:egel/dotfiles.git").as_deref(),
            Some("https://github.com/egel/dotfiles")
        );
        assert_eq!(
            normalize_remote("git@gitlab.com:group/proj.git").as_deref(),
            Some("https://gitlab.com/group/proj")
        );
        assert_eq!(
            normalize_remote("git@github.com:egel/dotfiles").as_deref(),
            Some("https://github.com/egel/dotfiles")
        );
    }

    #[test]
    fn normalizes_https_urls() {
        assert_eq!(
            normalize_remote("https://github.com/egel/dotfiles.git").as_deref(),
            Some("https://github.com/egel/dotfiles")
        );
        assert_eq!(
            normalize_remote("https://github.com/egel/dotfiles").as_deref(),
            Some("https://github.com/egel/dotfiles")
        );
    }

    #[test]
    fn rejects_unknown_schemes() {
        assert!(normalize_remote("ftp://example.com/repo.git").is_none());
    }

    #[test]
    fn infers_host_from_url() {
        assert_eq!(
            RepoInfo::from_url("https://github.com/a/b").host,
            Host::GitHub
        );
        assert_eq!(
            RepoInfo::from_url("https://gitlab.com/a/b").host,
            Host::GitLab
        );
        assert_eq!(
            RepoInfo::from_url("https://git.example.com/a/b").host,
            Host::Other
        );
    }

    #[test]
    fn github_compare_urls() {
        let info = RepoInfo::from_url("https://github.com/egel/dotfiles");
        assert_eq!(
            info.compare_url(Some("v3.1.0"), "v3.2.0"),
            "https://github.com/egel/dotfiles/compare/v3.1.0...v3.2.0"
        );
        assert_eq!(
            info.compare_url(None, "v1.0.0"),
            "https://github.com/egel/dotfiles/commits/v1.0.0"
        );
        assert_eq!(
            info.unreleased_url(Some("v3.2.0")),
            "https://github.com/egel/dotfiles/compare/v3.2.0...HEAD"
        );
    }

    #[test]
    fn gitlab_compare_urls() {
        let info = RepoInfo::from_url("https://gitlab.com/group/proj");
        assert_eq!(
            info.compare_url(Some("v1.0.0"), "v1.1.0"),
            "https://gitlab.com/group/proj/-/compare/v1.0.0...v1.1.0"
        );
        assert_eq!(
            info.unreleased_url(Some("v1.1.0")),
            "https://gitlab.com/group/proj/-/compare/v1.1.0...HEAD"
        );
    }
}
