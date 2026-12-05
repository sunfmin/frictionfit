//! A repository's origin URL, in one form: `<host>/<owner>/<repo>`,
//! lowercase, however git or gh wrote it.

/// The one form of a repository's URL: `https://github.com/o/r(.git)`,
/// `git@github.com:o/r(.git)`, `ssh://git@github.com/o/r` and
/// `git://github.com/o/r` are all `github.com/o/r`. None when it names no
/// host, owner and repository.
pub fn origin(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest.to_owned(),
        // scp's form, `git@github.com:o/r`: its colon parts host from path.
        None => match url.split_once(':') {
            Some((host, path)) => format!("{host}/{path}"),
            None => return None,
        },
    };
    let rest = match rest.split_once('@') {
        Some((user, after)) if !user.contains('/') => after.to_owned(),
        _ => rest,
    };
    let (host, path) = rest.split_once('/')?;
    // A port, as ssh:// may name one, is no part of which repository.
    let host = match host.split_once(':') {
        Some((name, _)) => name,
        None => host,
    };
    let (owner, repo) = owner_repo(path)?;
    named(host, owner, repo)
}

/// What `gh` takes for a repository, `o/r`, or a URL: its one form, on
/// github.com when it names no host.
pub fn gh_repo(spec: &str) -> Option<String> {
    if spec.contains("://") || spec.contains('@') {
        return origin(spec);
    }
    let (owner, repo) = owner_repo(spec)?;
    // `github.com/o/r`: its first part is a host.
    if owner.contains('.') {
        return origin(&format!("https://{spec}"));
    }
    named("github.com", owner, repo)
}

/// The repository and the file of a `gh api` endpoint that reads one's
/// source: `repos/<o>/<r>/contents/<path>`, `…/git/trees/<sha>`,
/// `…/git/blobs/<sha>`, with or without a leading `/` or the API's URL.
/// The file is the repository's root, `.`, when the endpoint names none.
pub fn gh_api(endpoint: &str) -> Option<(String, String)> {
    let endpoint = match endpoint.split_once('?') {
        Some((path, _)) => path,
        None => endpoint,
    };
    let endpoint = endpoint
        .strip_prefix("https://api.github.com")
        .unwrap_or(endpoint);
    let endpoint = endpoint.strip_prefix('/').unwrap_or(endpoint);
    let rest = endpoint.strip_prefix("repos/")?;
    let (owner, rest) = rest.split_once('/')?;
    let (repo, rest) = rest.split_once('/')?;
    let origin = named("github.com", owner, repo)?;
    let file = if let Some(path) = rest.strip_prefix("contents") {
        let path = path.trim_matches('/');
        if path.is_empty() {
            String::from(".")
        } else {
            path.to_owned()
        }
    } else if rest.starts_with("git/trees") || rest.starts_with("git/blobs") {
        String::from(".")
    } else {
        return None;
    };
    Some((origin, file))
}

/// The owner and the repository a path starts with, `.git` and slashes
/// trimmed.
fn owner_repo(path: &str) -> Option<(&str, &str)> {
    let path = path.trim_matches('/');
    let (owner, rest) = path.split_once('/')?;
    let repo = match rest.split_once('/') {
        Some((repo, _)) => repo,
        None => rest,
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    Some((owner, repo))
}

/// `<host>/<owner>/<repo>`, lowercase: none when a part is empty.
fn named(host: &str, owner: &str, repo: &str) -> Option<String> {
    if host.is_empty() || owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{host}/{owner}/{repo}").to_lowercase())
}
