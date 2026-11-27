// SPDX-License-Identifier: GPL-3.0-or-later
//! The redirect rules of the downloader. The address of a download holds the login token,
//! so a redirect shall not take it to an http origin that the user did not confirm.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use flutterplay_api::ConfirmedOrigins;
use flutterplay_offline::ReqwestDownloader;
use flutterplay_platform::{DownloadEvent, DownloadOutcome, DownloadRequest, Downloader};
use flutterplay_types::ServerProfile;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// The size of the file that the servers send. It is above the smallest size that the downloader accepts.
const FILE_BYTES: usize = 4096;

/// What a test server answers.
enum Answer {
    /// The status 302 with this address.
    Redirect(String),
    /// The status 200 with a file.
    File,
}

/// A small http server on the loopback interface. It answers each request with the same kind of answer
/// and remembers the paths of the requests.
struct Server {
    address: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    async fn start(answer: impl Fn(&str) -> Answer + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut head = Vec::new();
                let mut buffer = [0_u8; 1024];
                while !head.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut buffer).await {
                        Ok(0) | Err(_) => break,
                        Ok(count) => head.extend_from_slice(&buffer[..count]),
                    }
                }
                let text = String::from_utf8_lossy(&head).into_owned();
                let path = text
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .to_owned();
                seen.lock().expect("lock").push(path.clone());
                let answer = match answer(&path) {
                    Answer::Redirect(location) => format!(
                        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes(),
                    Answer::File => {
                        let mut bytes = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {FILE_BYTES}\r\nConnection: close\r\n\r\n"
                        )
                        .into_bytes();
                        bytes.extend(std::iter::repeat_n(7_u8, FILE_BYTES));
                        bytes
                    }
                };
                let _ = stream.write_all(&answer).await;
                let _ = stream.shutdown().await;
            }
        });
        Self { address, requests }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("lock").clone()
    }
}

/// The set of origins with the origin of one server that the user confirmed.
fn confirmed(server: &Server) -> ConfirmedOrigins {
    let mut profile = ServerProfile::new(&server.address, "ann");
    profile.confirm_plain_http();
    let origins = ConfirmedOrigins::default();
    origins.set_profile(&profile);
    origins
}

/// Download `url` into a new folder and return the outcome and the folder with the destination.
async fn download(
    url: String,
    origins: ConfirmedOrigins,
) -> (DownloadOutcome, tempfile::TempDir, String) {
    let downloader = ReqwestDownloader::new(tokio::runtime::Handle::current(), origins)
        .expect("the downloader starts");
    let (sender, receiver) = mpsc::channel();
    let sender = Mutex::new(sender);
    downloader.set_listener(Some(Arc::new(move |event| {
        if let DownloadEvent::Finished { outcome, .. } = event {
            let _ = sender.lock().expect("lock").send(outcome);
        }
    })));
    let folder = tempfile::tempdir().expect("a folder");
    let destination = folder.path().join("song.mp3").display().to_string();
    downloader.enqueue(DownloadRequest {
        id: 1,
        url,
        destination: destination.clone(),
        headers: Vec::new(),
        resume: false,
        expected_bytes: None,
    });
    let outcome =
        tokio::task::spawn_blocking(move || receiver.recv_timeout(Duration::from_secs(20)))
            .await
            .expect("the wait ends")
            .expect("the download ends");
    (outcome, folder, destination)
}

fn assert_stopped(outcome: &DownloadOutcome, destination: &str) {
    assert!(
        matches!(outcome, DownloadOutcome::Failed { error, .. } if error == "network"),
        "{outcome:?}"
    );
    assert!(!std::path::Path::new(destination).exists());
}

async fn file_server() -> Server {
    Server::start(|_| Answer::File).await
}

/// A server that redirects every request to `location`.
async fn redirecting_to(location: String) -> Server {
    Server::start(move |_| Answer::Redirect(location.clone())).await
}

fn assert_completed(outcome: &DownloadOutcome, destination: &str) {
    assert_eq!(
        outcome,
        &DownloadOutcome::Completed {
            bytes: FILE_BYTES as u64
        }
    );
    assert_eq!(
        std::fs::metadata(destination).expect("the file").len(),
        FILE_BYTES as u64
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_inside_the_same_origin_is_followed() {
    let server = Server::start(|path| {
        if path == "/start" {
            Answer::Redirect("/file".to_owned())
        } else {
            Answer::File
        }
    })
    .await;
    let (outcome, _folder, destination) = download(
        format!("{}/start", server.address),
        ConfirmedOrigins::default(),
    )
    .await;
    assert_completed(&outcome, &destination);
    assert_eq!(server.requests(), ["/start", "/file"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_an_unconfirmed_http_origin_stops() {
    let target = file_server().await;
    let source = redirecting_to(format!("{}/file", target.address)).await;
    let (outcome, _folder, destination) =
        download(format!("{}/start", source.address), confirmed(&source)).await;
    assert_stopped(&outcome, &destination);
    assert!(target.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_to_a_confirmed_http_origin_is_followed() {
    let target = file_server().await;
    let source = redirecting_to(format!("{}/file", target.address)).await;
    let (outcome, _folder, destination) =
        download(format!("{}/start", source.address), confirmed(&target)).await;
    assert_completed(&outcome, &destination);
    assert_eq!(target.requests(), ["/file"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_that_the_user_did_not_confirm_does_not_count() {
    let target = file_server().await;
    let source = redirecting_to(format!("{}/file", target.address)).await;
    let origins = ConfirmedOrigins::default();
    origins.set_profile(&ServerProfile::new(&target.address, "ann"));
    let (outcome, _folder, destination) =
        download(format!("{}/start", source.address), origins).await;
    assert_stopped(&outcome, &destination);
    assert!(target.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_of_more_than_fifty_redirects_stops() {
    let server = Server::start(|_| Answer::Redirect("/again".to_owned())).await;
    let (outcome, _folder, destination) = download(
        format!("{}/start", server.address),
        ConfirmedOrigins::default(),
    )
    .await;
    assert_stopped(&outcome, &destination);
    assert!(
        (50..=52).contains(&server.requests().len()),
        "{}",
        server.requests().len()
    );
}
