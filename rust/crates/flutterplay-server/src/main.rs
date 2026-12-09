// SPDX-License-Identifier: GPL-3.0-or-later
//! Headless daemon and WebUI server (`flutterplayd`) for flutterplay.

mod secret;
mod settings;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use flutterplay_core::{Core, CoreConfig, Platform, PlayerFactory};
use flutterplay_http::{HttpServerConfig, HttpServerHandle, WebUiAssets};
use flutterplay_mpv::{MpvAudioPlayer, Options as MpvOptions};
use flutterplay_platform::{AudioPlayer, EqSettings, LoadRequest, Paths, PlayerCaps, PlayerEvents};
use flutterplay_platform_linux::XdgPaths;

use crate::secret::FileSecretStore;
use crate::settings::{DEFAULT_BIND_ADDR, DEFAULT_HTTP_PORT, ServerSettings};

mod webui_assets {
    include!(concat!(env!("OUT_DIR"), "/webui_assets.rs"));
}

const APP_NAME: &str = "flutterplay";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct CliArgs {
    bind: Option<String>,
    port: Option<u16>,
    token: Option<String>,
    no_auth: bool,
    cors: bool,
    config_dir: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    ao: Option<String>,
    audio_device: Option<String>,
    help: bool,
    version: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CliParseError {
    MissingValue(&'static str),
    InvalidPort(String),
    UnknownFlag(String),
}

impl std::fmt::Display for CliParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingValue(flag) => write!(f, "missing value for {flag}"),
            Self::InvalidPort(val) => write!(f, "invalid port: {val}"),
            Self::UnknownFlag(flag) => write!(f, "unknown argument: {flag}"),
        }
    }
}

fn parse_cli_args<I, S>(args: I) -> Result<CliArgs, CliParseError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut parsed = CliArgs::default();
    let mut iter = args.into_iter().skip(1);

    while let Some(arg) = iter.next() {
        let arg = arg.as_ref();
        match arg {
            "-h" | "--help" => parsed.help = true,
            "-V" | "--version" => parsed.version = true,
            "--no-auth" => parsed.no_auth = true,
            "--cors" => parsed.cors = true,
            "--bind" => {
                let val = iter
                    .next()
                    .ok_or(CliParseError::MissingValue("--bind"))?;
                parsed.bind = Some(val.as_ref().to_owned());
            }
            "--port" => {
                let val = iter
                    .next()
                    .ok_or(CliParseError::MissingValue("--port"))?;
                let port = val
                    .as_ref()
                    .parse::<u16>()
                    .map_err(|_| CliParseError::InvalidPort(val.as_ref().to_owned()))?;
                parsed.port = Some(port);
            }
            "--token" => {
                let val = iter
                    .next()
                    .ok_or(CliParseError::MissingValue("--token"))?;
                parsed.token = Some(val.as_ref().to_owned());
            }
            "--config-dir" => {
                let val = iter
                    .next()
                    .ok_or(CliParseError::MissingValue("--config-dir"))?;
                parsed.config_dir = Some(PathBuf::from(val.as_ref()));
            }
            "--data-dir" => {
                let val = iter
                    .next()
                    .ok_or(CliParseError::MissingValue("--data-dir"))?;
                parsed.data_dir = Some(PathBuf::from(val.as_ref()));
            }
            "--ao" => {
                let val = iter.next().ok_or(CliParseError::MissingValue("--ao"))?;
                parsed.ao = Some(val.as_ref().to_owned());
            }
            "--audio-device" => {
                let val = iter
                    .next()
                    .ok_or(CliParseError::MissingValue("--audio-device"))?;
                parsed.audio_device = Some(val.as_ref().to_owned());
            }
            other => return Err(CliParseError::UnknownFlag(other.to_owned())),
        }
    }

    Ok(parsed)
}

fn print_help() {
    println!(
        "\
flutterplayd {} - headless flutterplay daemon and WebUI server

USAGE:
    flutterplayd [OPTIONS]

OPTIONS:
    --bind <ip>             Bind address (default: {DEFAULT_BIND_ADDR})
    --port <port>           HTTP/WebSocket port (default: {DEFAULT_HTTP_PORT})
    --token <token>         Bearer token for API/WebSocket auth
    --no-auth               Disable authentication even if a token is configured
    --cors                  Enable CORS headers
    --config-dir <path>     Override config directory
    --data-dir <path>       Override data directory
    --ao <driver>           Override mpv audio output driver (e.g. pulse, alsa, null)
    --audio-device <dev>    Override mpv audio device
    -h, --help              Print help information
    -V, --version           Print version information",
        env!("CARGO_PKG_VERSION")
    );
}

#[derive(Debug, Clone)]
struct ServerPaths {
    data: String,
    cache: String,
    config: String,
    download: String,
}

impl ServerPaths {
    fn resolve(
        config_override: Option<&PathBuf>,
        data_override: Option<&PathBuf>,
    ) -> Result<Self, String> {
        let xdg = XdgPaths::from_env(APP_NAME);
        match (xdg, config_override, data_override) {
            (Ok(paths), cfg, data) => Ok(Self {
                data: data
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| paths.data_dir()),
                cache: paths.cache_dir(),
                config: cfg
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| paths.config_dir()),
                download: paths.download_dir(),
            }),
            (Err(_), Some(cfg), Some(data)) => {
                let data_str = data.to_string_lossy().into_owned();
                let cfg_str = cfg.to_string_lossy().into_owned();
                Ok(Self {
                    cache: data.join("cache").to_string_lossy().into_owned(),
                    download: data.join("downloads").to_string_lossy().into_owned(),
                    data: data_str,
                    config: cfg_str,
                })
            }
            (Err(err), _, _) => Err(err.to_string()),
        }
    }
}

impl Paths for ServerPaths {
    fn data_dir(&self) -> String {
        self.data.clone()
    }

    fn cache_dir(&self) -> String {
        self.cache.clone()
    }

    fn config_dir(&self) -> String {
        self.config.clone()
    }

    fn download_dir(&self) -> String {
        self.download.clone()
    }
}

struct SilentPlayer;

impl AudioPlayer for SilentPlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }

    fn load(&self, _req: LoadRequest) {}
    fn set_paused(&self, _paused: bool) {}
    fn seek(&self, _position_ms: u64) {}
    fn set_speed(&self, _speed: f64) {}
    fn set_volume(&self, _volume: f32) {}
    fn set_equalizer(&self, _eq: Option<EqSettings>) {}
}

fn player_factory(options: MpvOptions, role: &'static str) -> PlayerFactory {
    Box::new(move |events: Arc<dyn PlayerEvents>| -> Arc<dyn AudioPlayer> {
        match MpvAudioPlayer::new(&options, events) {
            Ok(player) => Arc::new(player),
            Err(error) => {
                eprintln!(
                    "Warning: {role} audio player failed to start ({error}); using silent fallback"
                );
                Arc::new(SilentPlayer)
            }
        }
    })
}

fn is_loopback_bind(bind: &str) -> bool {
    matches!(bind.trim(), "127.0.0.1" | "::1" | "localhost")
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut sigint = signal(SignalKind::interrupt()).expect("install SIGINT handler");
        let mut sigterm = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = sigint.recv() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> ExitCode {
    let cli = match parse_cli_args(std::env::args()) {
        Ok(cli) => cli,
        Err(err) => {
            eprintln!("Error: {err}");
            eprintln!("Try 'flutterplayd --help' for more information.");
            return ExitCode::from(2);
        }
    };

    if cli.help {
        print_help();
        return ExitCode::SUCCESS;
    }

    if cli.version {
        println!("flutterplayd {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let paths = match ServerPaths::resolve(cli.config_dir.as_ref(), cli.data_dir.as_ref()) {
        Ok(paths) => paths,
        Err(err) => {
            eprintln!("Error: failed to resolve directories: {err}");
            return ExitCode::FAILURE;
        }
    };

    let config_dir = PathBuf::from(paths.config_dir());
    let data_dir = PathBuf::from(paths.data_dir());
    if let Err(err) = std::fs::create_dir_all(&data_dir) {
        eprintln!(
            "Error: failed to create data directory {}: {err}",
            data_dir.display()
        );
        return ExitCode::FAILURE;
    }

    let mut settings = ServerSettings::load(&config_dir);
    let mpv_options = settings.mpv_options(cli.ao.as_deref(), cli.audio_device.as_deref());

    let secrets = Arc::new(FileSecretStore::new(&data_dir));
    let platform = Platform {
        paths: Arc::new(paths),
        secrets,
        player: player_factory(mpv_options.clone(), "primary"),
        secondary_player: Some(player_factory(mpv_options, "secondary")),
        transport: None,
        group: Some(flutterplay_platform_linux::discovery::group_platform()),
        tracker_clock: flutterplay_core::system_tracker_clock(),
        sleep_clock: flutterplay_core::system_tracker_clock(),
    };

    let (core, mut updates) = Core::start(CoreConfig::default(), platform);
    settings.apply_to_core(&core);

    let bind = cli
        .bind
        .unwrap_or_else(|| settings.http_api.bind.clone());
    let port = cli.port.unwrap_or(settings.http_api.port);
    let token = if cli.no_auth {
        String::new()
    } else {
        cli.token
            .unwrap_or_else(|| settings.http_api.token.clone())
    };
    let cors_enabled = cli.cors || settings.http_api.cors_enabled;
    let lan = !is_loopback_bind(&bind);
    if lan && bind != "0.0.0.0" {
        eprintln!(
            "Note: HTTP server binds all interfaces (0.0.0.0) when non-loopback bind '{bind}' is requested"
        );
    }

    let http = HttpServerHandle::new(core.clone(), tokio::runtime::Handle::current());
    let status = http.reconfigure(HttpServerConfig {
        enabled: true,
        lan,
        port,
        token: token.clone(),
        cors_enabled,
        webui_assets: Some(WebUiAssets::new(webui_assets::lookup)),
    });

    if !status.running {
        eprintln!(
            "Error: failed to start HTTP server on port {port}: {}",
            status.last_error
        );
        core.shutdown().await;
        return ExitCode::FAILURE;
    }

    println!(
        "flutterplayd {} listening on http://{} (auth: {}, cors: {})",
        env!("CARGO_PKG_VERSION"),
        status.bound_address,
        if token.is_empty() {
            "disabled"
        } else {
            "enabled"
        },
        if cors_enabled { "enabled" } else { "disabled" }
    );

    let shutdown_fut = wait_for_shutdown_signal();
    tokio::pin!(shutdown_fut);

    loop {
        tokio::select! {
            _ = &mut shutdown_fut => {
                break;
            }
            maybe_update = updates.recv() => {
                match maybe_update {
                    Some(update) => {
                        http.apply_update(&update);
                        settings.on_update(&update, &core);
                    }
                    None => break,
                }
            }
        }
    }

    println!("Shutting down flutterplayd...");
    http.shutdown();
    core.shutdown().await;
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_cli_flags() {
        let args = [
            "flutterplayd",
            "--bind",
            "127.0.0.1",
            "--port",
            "9090",
            "--token",
            "my-token",
            "--no-auth",
            "--cors",
            "--config-dir",
            "/tmp/cfg",
            "--data-dir",
            "/tmp/data",
            "--ao",
            "null",
            "--audio-device",
            "alsa/default",
        ];

        let parsed = parse_cli_args(args).unwrap();
        assert_eq!(parsed.bind.as_deref(), Some("127.0.0.1"));
        assert_eq!(parsed.port, Some(9090));
        assert_eq!(parsed.token.as_deref(), Some("my-token"));
        assert!(parsed.no_auth);
        assert!(parsed.cors);
        assert_eq!(parsed.config_dir, Some(PathBuf::from("/tmp/cfg")));
        assert_eq!(parsed.data_dir, Some(PathBuf::from("/tmp/data")));
        assert_eq!(parsed.ao.as_deref(), Some("null"));
        assert_eq!(parsed.audio_device.as_deref(), Some("alsa/default"));
        assert!(!parsed.help);
        assert!(!parsed.version);
    }

    #[test]
    fn rejects_invalid_port_and_unknown_flag() {
        let bad_port = parse_cli_args(["flutterplayd", "--port", "not-a-number"]);
        assert_eq!(
            bad_port,
            Err(CliParseError::InvalidPort("not-a-number".to_owned()))
        );

        let missing = parse_cli_args(["flutterplayd", "--token"]);
        assert_eq!(missing, Err(CliParseError::MissingValue("--token")));

        let unknown = parse_cli_args(["flutterplayd", "--bogus"]);
        assert_eq!(
            unknown,
            Err(CliParseError::UnknownFlag("--bogus".to_owned()))
        );
    }

    #[test]
    fn webui_assets_lookup_maps_root_to_index_html() {
        let root = webui_assets::lookup("/");
        let index = webui_assets::lookup("index.html");
        assert!(root.is_some());
        assert_eq!(root.unwrap().0, "text/html; charset=utf-8");
        assert_eq!(root.unwrap().1, index.unwrap().1);
    }
}
