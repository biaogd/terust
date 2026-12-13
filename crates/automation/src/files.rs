use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::path::{Component, Path};
use terust_ssh::sftp::{
    FileAttributes, RawSftpSession, RemotePath, SftpError, SftpSession, StatusCode,
    transfer::write_atomic,
};
use tokio::io::AsyncReadExt;

const LIMIT: usize = 512 * 1024;
const DIRECTORY_LIMIT: usize = 500;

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

async fn checked(fs: Lookup<'_>, root: &str, input: &str, create: bool) -> Result<(String, bool)> {
    let path = Path::new(input);
    ensure!(
        path.starts_with(root)
            && !input.contains('\0')
            && !path.components().any(|c| c == Component::ParentDir),
        "outside_directory"
    );
    let canonical = fs.canonicalize(root).await?;
    ensure!(
        Path::new(canonical.to_str()?) == Path::new(root) && fs.is_dir(root).await?,
        "invalid_root"
    );
    let mut current = Path::new(root).to_owned();
    for part in path.strip_prefix(root)?.components() {
        current.push(part);
        match fs.symlink_metadata(current.to_str().unwrap()).await {
            Ok(meta) => ensure!(!meta.is_symlink(), "symlink_denied"),
            Err(SftpError::Status(s))
                if create && s.status_code == StatusCode::NoSuchFile && current == path =>
            {
                return Ok((input.to_owned(), false));
            }
            Err(_) => bail!("path_unavailable"),
        }
    }
    let real = fs.canonicalize(input).await?;
    ensure!(Path::new(real.to_str()?) == path, "outside_directory");
    Ok((input.into(), true))
}
pub async fn run(
    connection: SshConnection,
    policy: &Policy,
    op: &str,
    args: &Value,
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
            let data = if op == "upload_file" {
                STANDARD
                    .decode(string(args, "base64")?)
                    .context("invalid_base64")?
            } else {
                string(args, "text")?.as_bytes().to_vec()
            };
            ensure!(data.len() <= LIMIT, "file_too_large");
            if exists {
                ensure!(
                    meta.as_ref().is_some_and(|m| m.file_type().is_file())
                        && args["overwrite"] == true,
                    "overwrite_required"
                );
            }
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
