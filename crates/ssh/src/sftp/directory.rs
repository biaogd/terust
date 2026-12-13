use super::*;
use anyhow::ensure;

#[cfg(test)]
mod tests;

type Entries = Vec<(RemotePath, FileAttributes)>;

impl SftpConnection<RawSftpSession> {
    pub async fn read_directory_prefix(self, path: String, limit: usize) -> Result<Entries> {
        let (mut answer, reply) = oneshot::channel();
        // Keep the channel alive through CLOSE even if the caller times out.
        tokio::spawn(async move {
            let result = read_prefix(self.filesystem(), path, limit, &mut answer).await;
            let _ = answer.send(result);
        });
        reply.await.context("SFTP reader stopped")?
    }
}

async fn read_prefix(
    fs: &RawSftpSession,
    path: String,
    limit: usize,
    answer: &mut oneshot::Sender<Result<Entries>>,
) -> Result<Entries> {
    if limit == 0 || answer.is_closed() {
        return Ok(Vec::new());
    }
    let handle = fs.opendir(path).await?.handle;
    let read = async {
        let mut entries = Vec::new();
        let mut dots = 0;
        loop {
            let batch = match fs.readdir(handle.clone()).await {
                Ok(batch) => batch.files,
                Err(SftpError::Status(s)) if s.status_code == StatusCode::Eof => {
                    return Ok(entries);
                }
                Err(e) => return Err(e.into()),
            };
            ensure!(!batch.is_empty(), "Empty SFTP directory reply");
            for entry in batch {
                if entry.filename == "." || entry.filename == ".." {
                    dots += 1;
                    ensure!(dots <= 2, "Repeated SFTP directory markers");
                    continue;
                }
                entries.push((entry.filename, entry.attrs));
                if entries.len() == limit {
                    return Ok(entries);
                }
            }
        }
    };
    let result = tokio::select! {
        biased;
        _ = answer.closed() => Err(anyhow::anyhow!("SFTP listing cancelled")),
        result = read => result,
    };
    let closed = fs.close(handle).await;
    let entries = result?;
    closed?;
    Ok(entries)
}
