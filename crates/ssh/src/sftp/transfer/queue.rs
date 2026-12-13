use super::{ExistingFile, Outcome, Progress, Transfer};
use crate::sftp::{RemotePath, SftpConnection};
use anyhow::{Result, anyhow};
use std::sync::Arc;
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot, watch},
};

#[derive(Clone, Debug)]
pub enum JobState {
    Pending,
    Running,
    Completed,
    Cancelled,
    Failed {
        error: String,
        remote_partial: Option<RemotePath>,
    },
}

enum JobTarget {
    Sftp {
        connection: Arc<SftpConnection>,
        transfer: Transfer,
    },
    Local {
        source: std::path::PathBuf,
        target: std::path::PathBuf,
    },
    RemoteToRemote {
        source_connection: Arc<SftpConnection>,
        target_connection: Arc<SftpConnection>,
        source: RemotePath,
        target: RemotePath,
    },
}

struct Pending {
    job: JobTarget,
    existing: ExistingFile,
    cancel: oneshot::Receiver<()>,
    progress: watch::Sender<Progress>,
    state: watch::Sender<JobState>,
}

/// A queue owns its worker independently from the SFTP browser or terminal tab.
pub struct TransferQueue {
    requests: mpsc::Sender<Pending>,
}

pub struct TransferJob {
    cancel: Option<oneshot::Sender<()>>,
    state: watch::Receiver<JobState>,
    progress: watch::Receiver<Progress>,
}

impl TransferQueue {
    pub fn new(executor: &Handle) -> Self {
        let (requests, mut jobs) = mpsc::channel::<Pending>(64);
        executor.spawn(async move {
            while let Some(job) = jobs.recv().await {
                job.state.send_replace(JobState::Running);
                let result = match job.job {
                    JobTarget::Sftp {
                        connection,
                        transfer,
                    } => {
                        transfer
                            .run(&connection, job.existing, job.cancel, job.progress)
                            .await
                    }
                    JobTarget::Local { source, target } => {
                        Transfer::run_local(
                            &source,
                            &target,
                            job.existing,
                            job.cancel,
                            job.progress,
                        )
                        .await
                    }
                    JobTarget::RemoteToRemote {
                        source_connection,
                        target_connection,
                        source,
                        target,
                    } => {
                        Transfer::run_remote_to_remote(
                            &source_connection,
                            &target_connection,
                            &source,
                            &target,
                            job.existing,
                            job.cancel,
                            job.progress,
                        )
                        .await
                    }
                };
                let state = match result {
                    Outcome::Completed => JobState::Completed,
                    Outcome::Cancelled => JobState::Cancelled,
                    Outcome::Failed {
                        error,
                        remote_partial,
                    } => JobState::Failed {
                        error: format!("{error:#}"),
                        remote_partial,
                    },
                };
                job.state.send_replace(state);
            }
        });
        Self { requests }
    }

    pub fn enqueue(
        &self,
        connection: Arc<SftpConnection>,
        transfer: Transfer,
        existing: ExistingFile,
    ) -> Result<TransferJob> {
        self.push(
            JobTarget::Sftp {
                connection,
                transfer,
            },
            existing,
        )
    }

    pub fn enqueue_local(
        &self,
        source: std::path::PathBuf,
        target: std::path::PathBuf,
        existing: ExistingFile,
    ) -> Result<TransferJob> {
        self.push(JobTarget::Local { source, target }, existing)
    }

    pub fn enqueue_remote_to_remote(
        &self,
        source_connection: Arc<SftpConnection>,
        target_connection: Arc<SftpConnection>,
        source: RemotePath,
        target: RemotePath,
        existing: ExistingFile,
    ) -> Result<TransferJob> {
        self.push(
            JobTarget::RemoteToRemote {
                source_connection,
                target_connection,
                source,
                target,
            },
            existing,
        )
    }

    fn push(&self, job: JobTarget, existing: ExistingFile) -> Result<TransferJob> {
        let (cancel, stop) = oneshot::channel();
        let (progress, updates) = watch::channel(Progress::default());
        let (state, status) = watch::channel(JobState::Pending);
        self.requests
            .try_send(Pending {
                job,
                existing,
                cancel: stop,
                progress,
                state,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => anyhow!("Transfer queue is full"),
                mpsc::error::TrySendError::Closed(_) => anyhow!("Transfer queue stopped"),
            })?;
        Ok(TransferJob {
            cancel: Some(cancel),
            state: status,
            progress: updates,
        })
    }
}

impl TransferJob {
    pub fn state(&self) -> &watch::Receiver<JobState> {
        &self.state
    }

    pub fn progress(&self) -> &watch::Receiver<Progress> {
        &self.progress
    }

    pub fn cancel(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }
}
