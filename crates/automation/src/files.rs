use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use terust_ssh::sftp::{
    FileAttributes, RawSftpSession, RemotePath, SftpError, SftpSession, StatusCode,
    transfer::{upload_atomic, write_atomic},
};
use tokio::io::AsyncReadExt;

const LIMIT: usize = 512 * 1024;
const DIRECTORY_LIMIT: usize = 500;
mod inspect;
pub(crate) use inspect::{Batch, Gate};

pub(super) struct LocalUpload(String);

impl LocalUpload {
    // Do not probe the local filesystem until Desktop has approved this request.
    pub(super) fn parse(args: &Value) -> Result<Option<Self>> {
        ensure!(
            args.get("local_path").is_some() != args.get("base64").is_some(),
            "invalid_arguments"
        );
        if args.get("local_path").is_none() {
            return Ok(None);
        }
        let source = string(args, "local_path")?;
        let path = std::path::Path::new(source);
        ensure!(
            path.is_absolute()
                && path.file_name().is_some()
                && !path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
                && valid_name(source),
            "invalid_arguments"
        );
        Ok(Some(Self(source.to_owned())))
    }

    pub(super) fn request(&self, args: &Value) -> Result<String> {
        let dest = string(args, "path")?;
        let replace = if args["overwrite"] == true {
            "Yes"
        } else {
            "No"
        };
        Ok(format!(
            "Upload one local file via SFTP\nLocal file  {:?}\nRemote file  {dest:?}\nAllow overwrite  {replace}",
            self.0
        ))
    }

    async fn open(self) -> Result<tokio::fs::File> {
        let file = tokio::task::spawn_blocking(move || {
            terust_platform::open_upload_source(self.0.as_ref())
        })
        .await?
        .context("local_file_unavailable")?;
        Ok(tokio::fs::File::from_std(file))
    }
}

fn valid_name(s: &str) -> bool {
    s.len() <= 8192
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

// Reject invalid writes before requesting approval. The SFTP channel still
// checks canonical paths and symlinks immediately before use.
pub(super) fn validate_destination(args: &Value, op: &str, root: &str) -> Result<()> {
    let base = components(root)?;
    let check = |key| -> Result<()> {
        let path = string(args, key)?;
        ensure!(valid_name(path), "invalid_arguments");
        let parts = components(path)?;
        ensure!(
            parts.starts_with(&base) && parts.len() > base.len(),
            "outside_directory"
        );
        Ok(())
    };
    check("path")?;
    if op == "rename_file" {
        check("destination")?;
    }
    Ok(())
}

pub(super) fn review(op: &str, args: &Value) -> Result<String> {
    let path = string(args, "path")?;
    let overwrite = args["overwrite"] == true;
    let request = match op {
        "rename_file" => format!(
            "SFTP rename\nFrom  {path:?}\nTo  {:?}",
            string(args, "destination")?
        ),
        "write_file" | "upload_file" => {
            let bytes = if op == "write_file" {
                string(args, "text")?.len()
            } else {
                STANDARD
                    .decode(string(args, "base64")?)
                    .context("invalid_base64")?
                    .len()
            };
            ensure!(bytes <= LIMIT, "file_too_large");
            format!(
                "SFTP {op}\nRemote file  {path:?}\nSize  {bytes} bytes\nAllow overwrite  {overwrite}"
            )
        }
        _ => bail!("unknown_tool"),
    };
    Ok(request)
}

// Validate each path on the same channel used for the subsequent operation.
#[derive(Clone, Copy)]
enum Lookup<'a> {
    Files(&'a SftpSession),
    Directory(&'a RawSftpSession),
}

impl Lookup<'_> {
    async fn canonicalize(self, path: &str) -> Result<RemotePath> {
        match self {
            Self::Files(fs) => Ok(fs.canonicalize(path).await?),
            Self::Directory(fs) => fs
                .realpath(path)
                .await?
                .files
                .into_iter()
                .next()
                .map(|f| f.filename)
                .context("path_unavailable"),
        }
    }
    async fn symlink_metadata(self, path: &str) -> Result<FileAttributes, SftpError> {
        match self {
            Self::Files(fs) => fs.symlink_metadata(path).await,
            Self::Directory(fs) => Ok(fs.lstat(path).await?.attrs),
        }
    }
    async fn is_dir(self, path: &str) -> Result<bool> {
        Ok(match self {
            Self::Files(fs) => fs.metadata(path).await?.is_dir(),
            Self::Directory(fs) => fs.stat(path).await?.attrs.is_dir(),
        })
    }
}

// SFTP paths use POSIX components even on a Windows client. Never reinterpret
// a backslash or drive prefix as a local separator while checking a grant.
fn components(path: &str) -> Result<Vec<&str>> {
    ensure!(
        path.starts_with('/') && !path.contains('\0'),
        "outside_directory"
    );
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => bail!("outside_directory"),
            _ => parts.push(part),
        }
    }
    Ok(parts)
}

#[test]
fn sftp_grants_use_remote_components_on_all_platforms() -> Result<()> {
    let root = components("/srv/shared/")?;
    assert!(components("/srv/shared/./a")?.starts_with(&root));
    assert!(!components("/srv/shared2/a")?.starts_with(&root));
    assert!(!components(r"/srv/shared\file")?.starts_with(&root));
    assert!(components("/srv/shared/../private").is_err());
    assert!(components(r"C:\srv\shared").is_err());
    Ok(())
}

async fn checked(fs: Lookup<'_>, root: &str, input: &str, create: bool) -> Result<(String, bool)> {
    let path = components(input)?;
    let base = components(root)?;
    let relative = path
        .strip_prefix(base.as_slice())
        .context("outside_directory")?;
    let canonical = fs.canonicalize(root).await?;
    ensure!(
        components(canonical.to_str()?)? == base && fs.is_dir(root).await?,
        "invalid_root"
    );
    let mut current = root.trim_end_matches('/').to_owned();
    for (index, part) in relative.iter().enumerate() {
        current.push('/');
        current.push_str(part);
        match fs.symlink_metadata(&current).await {
            Ok(meta) => ensure!(!meta.is_symlink(), "symlink_denied"),
            Err(SftpError::Status(s))
                if create
                    && s.status_code == StatusCode::NoSuchFile
                    && index + 1 == relative.len() =>
            {
                return Ok((input.to_owned(), false));
            }
            Err(_) => bail!("path_unavailable"),
        }
    }
    let real = fs.canonicalize(input).await?;
    ensure!(components(real.to_str()?)? == path, "outside_directory");
    Ok((input.into(), true))
}
pub(super) async fn run(
    connection: SshConnection,
    policy: &Policy,
    op: &str,
    args: &Value,
    local: Option<LocalUpload>,
) -> Result<Value> {
    let input = string(args, "path")?;
    if op == "list_directory" {
        let reader = connection
            .open_directory_reader()
            .await
            .context("sftp_unavailable")?;
        let (path, _) = checked(
            Lookup::Directory(reader.filesystem()),
            &policy.root,
            input,
            false,
        )
        .await?;
        let prefix = reader
            .read_directory_prefix(path, DIRECTORY_LIMIT + 1)
            .await?;
        let truncated = prefix.len() > DIRECTORY_LIMIT;
        let entries = prefix
            .into_iter()
            .take(DIRECTORY_LIMIT)
            .map(|(name, meta)| {
                json!({
                    "name":name.to_string_lossy(),
                    "directory":meta.is_dir(),
                    "size":meta.len(),
                    "symlink":meta.is_symlink()
                })
            })
            .collect::<Vec<_>>();
        return Ok(json!({"truncated":truncated,"entries":entries}));
    }
    let sftp = connection.open_sftp().await.context("sftp_unavailable")?;
    let fs = sftp.filesystem();
    let writing = matches!(op, "write_file" | "upload_file");
    let (path, exists) = checked(Lookup::Files(fs), &policy.root, input, writing).await?;
    let meta = if exists {
        Some(fs.metadata(path.as_str()).await?)
    } else {
        None
    };
    match op {
        "file_stat" => {
            let m = meta.context("not_found")?;
            Ok(
                json!({"directory":m.is_dir(),"size":m.len(),"modified":m.mtime,"permissions":m.permissions}),
            )
        }
        "read_file" | "download_file" => {
            ensure!(
                meta.is_some_and(|m| m.file_type().is_file()),
                "not_regular_file"
            );
            let mut bytes = vec![];
            fs.open(path)
                .await?
                .take((LIMIT + 1) as u64)
                .read_to_end(&mut bytes)
                .await?;
            ensure!(bytes.len() <= LIMIT, "file_too_large");
            if op == "download_file" {
                Ok(json!({"base64":STANDARD.encode(bytes)}))
            } else {
                Ok(json!({"text":String::from_utf8(bytes).context("not_utf8")?}))
            }
        }
        "write_file" | "upload_file" => {
            if exists {
                ensure!(
                    meta.as_ref().is_some_and(|m| m.file_type().is_file())
                        && args["overwrite"] == true,
                    "overwrite_required"
                );
            }
            if let Some(upload) = local {
                let written = upload_atomic(sftp, path.into(), upload.open().await?, meta).await?;
                return Ok(json!({"written":written}));
            }
            let data = if op == "upload_file" {
                STANDARD
                    .decode(string(args, "base64")?)
                    .context("invalid_base64")?
            } else {
                string(args, "text")?.as_bytes().to_vec()
            };
            ensure!(data.len() <= LIMIT, "file_too_large");
            let written = data.len();
            write_atomic(sftp, path.into(), data, meta).await?;
            Ok(json!({"written":written}))
        }
        "rename_file" => {
            let (to, exists) = checked(
                Lookup::Files(fs),
                &policy.root,
                string(args, "destination")?,
                true,
            )
            .await?;
            ensure!(
                !exists && meta.is_some_and(|m| m.file_type().is_file()),
                "invalid_destination"
            );
            fs.rename(path, to).await?;
            Ok(json!({"renamed":true}))
        }
        _ => bail!("unknown_tool"),
    }
}
