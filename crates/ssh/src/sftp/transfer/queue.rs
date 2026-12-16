use super::{ExistingFile, Outcome, Progress, Transfer, resume};
use crate::sftp::{RemotePath, SftpConnection};
use anyhow::{Result, anyhow};
use std::sync::Arc;
use tokio::{
    runtime::Handle,
    sync::{Semaphore, mpsc, oneshot, watch},
};

#[derive(Clone, Debug)]
pub enum JobState {
    Pending,
    Running,
    Paused,
    WaitingForConnection,
    WaitingForCleanup,
    Verifying {
        percent: u8,
    },
    Completed,
    Cancelled,
    Failed {
        error: String,
        remote_partial: Option<RemotePath>,
    },
}

impl JobState {
    pub fn needs_connection(&self) -> bool {
        matches!(self, Self::WaitingForConnection | Self::WaitingForCleanup)
    }

    pub fn finished(&self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Cancelled | Self::Failed { .. }
        )
    }
}

impl From<Outcome> for JobState {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Completed => Self::Completed,
            Outcome::Cancelled => Self::Cancelled,
            Outcome::Failed {
                error,
                remote_partial,
            } => Self::Failed {
                error: format!("{error:#}"),
                remote_partial,
            },
        }
    }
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
    _capacity: tokio::sync::OwnedSemaphorePermit,
    controls: Option<mpsc::Receiver<resume::Command>>,
    job: JobTarget,
    existing: ExistingFile,
    cancel: oneshot::Receiver<()>,
    progress: watch::Sender<Progress>,
    state: watch::Sender<JobState>,
}

/// A queue owns its worker independently from the SFTP browser or terminal tab.
pub struct TransferQueue {
    requests: mpsc::Sender<Pending>,
    capacity: Arc<Semaphore>,
}

pub struct TransferJob {
    controls: Option<mpsc::Sender<resume::Command>>,
    cancel: Option<oneshot::Sender<()>>,
    state: watch::Receiver<JobState>,
    progress: watch::Receiver<Progress>,
}

impl TransferQueue {
    pub fn new(executor: &Handle) -> Self {
        let (requests, mut jobs) = mpsc::channel::<Pending>(64);
        executor.spawn(async move {
            let lane = Arc::new(Semaphore::new(1));
            while let Some(job) = jobs.recv().await {
                let slot = lane.clone().acquire_owned().await.unwrap();
                if let Some(controls) = job.controls {
                    let JobTarget::Sftp {
                        connection,
                        transfer,
                    } = job.job
                    else {
                        unreachable!("Only file uploads and downloads can be resumed");
                    };
                    let lane = lane.clone();
                    tokio::spawn(async move {
                        let _capacity = job._capacity;
                        let mut session = resume::Session {
                            connection,
                            controls,
                            cancel: job.cancel,
                            progress: job.progress,
                            state: job.state,
                        };
                        let result = session.run(transfer, job.existing, lane, slot).await;
                        session.state.send_replace(result.into());
                    });
                    continue;
                }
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
                job.state.send_replace(result.into());
            }
        });
        Self {
            requests,
            capacity: Arc::new(Semaphore::new(65)),
        }
    }

    /// The caller supplies a freshly authenticated connection on disconnect.
    /// Paused and disconnected jobs yield the queue to other transfers.
    pub fn enqueue_resumable(
        &self,
        connection: Arc<SftpConnection>,
        transfer: Transfer,
        existing: ExistingFile,
    ) -> Result<TransferJob> {
        anyhow::ensure!(
            matches!(
                transfer,
                Transfer::Upload { .. } | Transfer::Download { .. }
            ),
            "Expected an upload or download"
        );
        self.submit(
            JobTarget::Sftp {
                connection,
                transfer,
            },
            existing,
            true,
        )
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
        self.submit(job, existing, false)
    }

    fn submit(
        &self,
        job: JobTarget,
        existing: ExistingFile,
        resumable: bool,
    ) -> Result<TransferJob> {
        let capacity = self
            .capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| anyhow!("Transfer queue is full"))?;
        let (controls, receiver) = if resumable {
            let (tx, rx) = mpsc::channel(1);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let (cancel, stop) = oneshot::channel();
        let (progress, updates) = watch::channel(Progress::default());
        let (state, status) = watch::channel(JobState::Pending);
        self.requests
            .try_send(Pending {
                _capacity: capacity,
                controls: receiver,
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
            controls,
            cancel: Some(cancel),
            state: status,
            progress: updates,
        })
    }
}

impl TransferJob {
    pub fn can_pause(&self) -> bool {
        self.controls.is_some()
    }

    pub fn pause(&self) {
        if let Some(tx) = &self.controls
            && matches!(
                *self.state.borrow(),
                JobState::Running | JobState::Verifying { .. } | JobState::WaitingForConnection
            )
        {
            let _ = tx.try_send(resume::Command::Pause);
        }
    }

    pub fn resume(&self, connection: Arc<SftpConnection>) -> Result<()> {
        let tx = self
            .controls
            .as_ref()
            .ok_or_else(|| anyhow!("Cannot resume this transfer"))?;
        anyhow::ensure!(
            matches!(
                *self.state.borrow(),
                JobState::Paused | JobState::WaitingForConnection | JobState::WaitingForCleanup
            ),
            "Transfer is not paused"
        );
        tx.try_send(resume::Command::Continue(connection))
            .map_err(|_| anyhow!("Transfer already resuming"))
    }

    pub fn state(&self) -> &watch::Receiver<JobState> {
        &self.state
    }

    pub fn progress(&self) -> &watch::Receiver<Progress> {
        &self.progress
    }

    pub fn cancel(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        } else if matches!(*self.state.borrow(), JobState::WaitingForCleanup) {
            self.controls = None;
        }
    }
}
