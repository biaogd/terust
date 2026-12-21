use super::{
    CopyRequest, ExistingFile, FileBrowser, JobState, PendingCopy, RemoteEndpoint, Side, SshClient,
    SshIdentity, Transfer, Vault, connect, pane,
};
use crate::workspace::sftp::Directory;
use crate::{
    hosts::HostsPage,
    openssh::{key, start_openssh},
};
use gpui::{AppContext, Modifiers, TestAppContext, px, size};
use gpui_component::Root;
use std::{
    fs,
    net::Ipv4Addr,
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicU64, Ordering},
};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use terust_model::{Authentication, Endpoint, HostProfile, KnownHost, KnownHosts, SshTarget};
use tokio::{
    io::{self, AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

#[tokio::test(start_paused = true)]
async fn sftp_retry_countdown_tracks_the_actual_delay() {
    let (tx, mut rx) = tokio::sync::watch::channel(0);
    let start = tokio::time::Instant::now();
    let task = tokio::spawn(async move { super::backoff(4, &tx).await });
    for remaining in (0..=4).rev() {
        rx.changed().await.unwrap();
        assert_eq!(*rx.borrow_and_update(), remaining);
        assert_eq!(start.elapsed().as_secs(), 4 - remaining);
    }
    task.await.unwrap();
    assert!(rx.changed().await.is_err());
}

#[gpui::test]
fn sftp_upload_auto_resume(cx: &mut TestAppContext) {
    disconnected_transfer(cx, Scenario::Upload);
}

#[gpui::test]
fn sftp_download_auto_resume(cx: &mut TestAppContext) {
    disconnected_transfer(cx, Scenario::Download);
}

#[gpui::test]
fn sftp_stalled_download_auto_resume(cx: &mut TestAppContext) {
    disconnected_transfer(cx, Scenario::Stalled);
}

#[gpui::test]
fn sftp_cancel_offline_upload_cleans_without_auto_resume(cx: &mut TestAppContext) {
    disconnected_transfer(cx, Scenario::Cancel);
}

#[gpui::test]
fn sftp_pause_and_resume_buttons(cx: &mut TestAppContext) {
    disconnected_transfer(cx, Scenario::Manual);
}

#[gpui::test]
fn sftp_revoked_trust_blocks_auto_resume(cx: &mut TestAppContext) {
    disconnected_transfer(cx, Scenario::Revoked);
}

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    Upload,
    Download,
    Stalled,
    Cancel,
    Manual,
    Revoked,
}

const MIB: usize = 1024 * 1024;

// Count encrypted bytes in the payload direction, including SSH overhead.
// Drop the first transport mid-file and refuse the first reconnect.
async fn relay(
    listener: TcpListener,
    port: u16,
    scenario: Scenario,
    resumed: Arc<AtomicU64>,
    pause_clicked: Arc<tokio::sync::Notify>,
) {
    let upload = matches!(scenario, Scenario::Upload | Scenario::Cancel);
    let mut silent = None;
    for turn in 0..3 {
        let (client, _) = listener.accept().await.unwrap();
        if turn == 1 {
            drop(client);
            continue;
        }
        let server = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let (mut from, mut to) = if upload {
            (client, server)
        } else {
            (server, client)
        };
        let (mut input, mut back) = from.split();
        let (mut reply, mut output) = to.split();
        let forward = async {
            let mut buf = vec![0; 32768];
            let mut bytes = 0;
            loop {
                let n = input.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                output.write_all(&buf[..n]).await?;
                bytes += n;
                if scenario == Scenario::Manual {
                    // Keep data in flight until the first real UI click, even
                    // if the initial window render is slower than loopback.
                    if turn == 0 && bytes - n < 3 * MIB && bytes >= 3 * MIB {
                        pause_clicked.notified().await;
                    }
                } else if turn == 0 && bytes >= 5 * MIB {
                    break;
                }
                if turn == 2 {
                    resumed.fetch_add(n as u64, Ordering::Relaxed);
                }
            }
            Ok::<_, std::io::Error>(())
        };
        tokio::select! {
            _ = forward => {}
            _ = io::copy(&mut reply, &mut back) => {}
        }
        if turn == 0 && scenario == Scenario::Stalled {
            // Keep the TCP sockets open without forwarding any more bytes.
            silent = Some((from, to));
        }
    }
    drop(silent);
}

fn disconnected_transfer(cx: &mut TestAppContext, scenario: Scenario) {
    let upload = matches!(scenario, Scenario::Upload | Scenario::Cancel);
    let data = tempfile::tempdir().unwrap();
    let identity = data.path().join("identity");
    key(&identity, "").unwrap();
    let user = std::env::var("USER").unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (_server, port) = runtime
        .block_on(start_openssh(
            data.path(),
            &user,
            "Subsystem sftp internal-sftp",
        ))
        .unwrap();
    let listener = runtime
        .block_on(TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))
        .unwrap();
    let endpoint = Endpoint {
        address: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
    };
    let bytes = Arc::new(AtomicU64::new(0));
    let pause_clicked = Arc::new(tokio::sync::Notify::new());
    runtime.spawn(relay(
        listener,
        port,
        scenario,
        bytes.clone(),
        pause_clicked.clone(),
    ));
    let vault = Vault::open(Path::new(":memory:")).unwrap();
    let mut direct = endpoint.clone();
    direct.port = port;
    let pin = runtime
        .block_on(terust_ssh::server_host_key(&direct))
        .unwrap();
    vault.trust(&endpoint, &pin.fingerprint).unwrap();
    let host = vault
        .save_with_password(
            None,
            &HostProfile {
                label: "Files".into(),
                group: String::new(),
                target: SshTarget {
                    endpoint,
                    username: user,
                    auth: Authentication::PrivateKey {
                        path: identity.display().to_string(),
                    },
                },
                ssh_theme: None,
                agent_forwarding: false,
                host_chain: Vec::new(),
                telnet: None,
                backspace: Default::default(),
            },
            None,
        )
        .unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    let dir = data.path().join("files");
    fs::create_dir(&dir).unwrap();
    let source = dir.join("source");
    let target = dir.join("target");
    let content: Vec<_> = (0..12 * MIB + 751).map(|i| (i % 251) as u8).collect();
    fs::write(&source, &content).unwrap();
    fs::write(&target, b"original").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o751)).unwrap();
    let side = Side::Right;
    let remote = RemoteEndpoint {
        side,
        host,
        identity: SshIdentity {
            proxies: vec![None],
            jumps: Vec::new(),
            endpoint: vault.login(host).unwrap().host.profile.target.endpoint,
            username: std::env::var("USER").unwrap(),
            fingerprint: pin.fingerprint,
        },
    };
    let connection = runtime.block_on(connect(&vault, &remote)).unwrap();
    if scenario == Scenario::Revoked {
        vault
            .forget_known_host(&KnownHost {
                endpoint: remote.identity.endpoint.clone(),
                fingerprint: remote.identity.fingerprint.clone(),
            })
            .unwrap();
    }
    if scenario == Scenario::Stalled {
        connection.filesystem().set_timeout(1);
    }
    let directory = runtime
        .block_on(Directory::read(&connection, dir.to_str().unwrap().into()))
        .unwrap();
    let request = CopyRequest {
        source_remote: (!upload).then(|| remote.clone()),
        target_remote: upload.then_some(remote),
        target_side: if upload { Side::Right } else { Side::Left },
        kind: pane::FileKind::Regular,
        transfer: if upload {
            Transfer::Upload {
                local: source,
                remote: target.to_str().unwrap().into(),
            }
        } else {
            Transfer::Download {
                remote: source.to_str().unwrap().into(),
                local: target.clone(),
            }
        },
    };
    cx.update(gpui_component::init);
    let mut view = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        let browser = cx.new(|cx| FileBrowser::new(hosts, ssh, &Default::default(), w, cx));
        browser.update(cx, |page, cx| {
            let pane = &mut page.remote[side.index()];
            pane.connection = Some((connection, directory));
            pane.host = Some(host);
            pane.label = Some("Files".to_owned());
            page.enqueue_copy(
                PendingCopy {
                    request,
                    retry_job: None,
                },
                ExistingFile::Replace,
                w,
                cx,
            );
        });
        view = Some(browser.clone());
        Root::new(browser, w, cx)
    });
    let view = view.unwrap();
    if scenario == Scenario::Manual {
        w.simulate_resize(size(px(740.), px(510.)));
    } else {
        w.simulate_resize(size(px(1200.), px(760.)));
    }
    let mut pause_bounds = None;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut partial = None;
    let mut clicked_pause = false;
    let mut clicked_resume = false;
    loop {
        w.run_until_parked();
        let (status, progress, error) = w.update(|_, cx| {
            let page = view.read(cx);
            let job = &page.transfers.jobs[0];
            (job.state.clone(), job.progress, job.reconnect_error.clone())
        });
        if scenario == Scenario::Revoked && error.is_some() {
            assert!(matches!(status, JobState::WaitingForConnection));
            assert!(w.debug_bounds("sftp-transfer-resume").is_some());
            assert_eq!(fs::read(&target).unwrap(), b"original");
            assert_eq!(bytes.load(Ordering::Relaxed), 0);
            return;
        }
        assert!(error.is_none(), "{error:?}");
        assert!(Instant::now() < deadline, "{status:?} {progress:?}");
        match status {
            JobState::Running
                if scenario == Scenario::Manual && !clicked_pause && progress.bytes > 0 =>
            {
                let pause = w.debug_bounds("sftp-transfer-pause").unwrap();
                let cancel = w.debug_bounds("sftp-transfer-cancel").unwrap();
                let track = w.debug_bounds("sftp-transfer-track-0").unwrap();
                assert!(w.debug_bounds("sftp-direction-arrow-down").is_some());
                assert!(track.size.width >= px(260.) && track.right() <= pause.left());
                assert!(pause.right() <= cancel.left() && cancel.right() <= px(740.));
                pause_bounds = Some(pause);
                w.simulate_click(pause.center(), Modifiers::default());
                clicked_pause = true;
                pause_clicked.notify_one();
            }
            JobState::Paused if scenario == Scenario::Manual && !clicked_resume => {
                assert!(progress.bytes > 0);
                assert_eq!(fs::read(&target).unwrap(), b"original");
                let resume = w.debug_bounds("sftp-transfer-resume").unwrap();
                assert_eq!(Some(resume), pause_bounds);
                w.simulate_click(resume.center(), Modifiers::default());
                clicked_resume = true;
            }
            JobState::Completed if scenario == Scenario::Manual => {
                assert!(clicked_pause && clicked_resume);
                assert_eq!(fs::read(&target).unwrap(), content);
                return;
            }
            JobState::Completed
                if scenario != Scenario::Cancel && scenario != Scenario::Revoked =>
            {
                break;
            }
            JobState::Completed => panic!("Cancelled upload was published"),
            JobState::Cancelled if scenario == Scenario::Cancel => break,
            JobState::WaitingForConnection if partial.is_none() => {
                assert_eq!(fs::read(&target).unwrap(), b"original");
                assert!(progress.bytes > 0);
                let path = fs::read_dir(&dir)
                    .unwrap()
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.extension().is_some_and(|ext| ext == "part"))
                    .unwrap();
                let meta = fs::metadata(&path).unwrap();
                assert!(meta.len() > 2 * MIB as u64);
                assert_eq!(meta.permissions().mode() & 0o077, 0);
                assert!(w.debug_bounds("sftp-transfer-pause").is_some());
                partial = Some(path);
                if scenario == Scenario::Cancel {
                    let point = w.debug_bounds("sftp-transfer-cancel").unwrap().center();
                    w.simulate_click(point, Modifiers::default());
                }
            }
            JobState::Failed { .. } | JobState::Cancelled => panic!("{status:?}"),
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!partial.unwrap().exists());
    let resumed = bytes.load(Ordering::Relaxed);
    if scenario == Scenario::Cancel {
        assert!(resumed < MIB as u64);
        assert_eq!(fs::read(&target).unwrap(), b"original");
        return;
    }
    assert!(
        (MIB as u64..content.len() as u64).contains(&resumed),
        "Second connection transferred {resumed} bytes"
    );
    assert_eq!(fs::read(&target).unwrap(), content);
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o751
    );
    w.update(|_, cx| {
        assert!(
            !view.read(cx).remote[side.index()]
                .connection
                .as_ref()
                .unwrap()
                .0
                .is_closed()
        )
    });
}
