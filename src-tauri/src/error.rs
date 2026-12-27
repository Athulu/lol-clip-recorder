//! Błąd przekazywany do interfejsu: kod z parametrami, który tłumaczy `src/i18n.ts`.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::config::ConfigError;
use crate::ffmpeg::{FfmpegError, InvalidSetting};
use crate::library::LibraryError;
use crate::riot_api::RiotApiError;
use crate::session::SessionError;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErrorInfo {
    pub code: &'static str,
    pub params: BTreeMap<&'static str, String>,
}

impl ErrorInfo {
    pub fn new(code: &'static str) -> Self {
        Self {
            code,
            params: BTreeMap::new(),
        }
    }

    pub fn with(mut self, name: &'static str, value: impl fmt::Display) -> Self {
        self.params.insert(name, value.to_string());
        self
    }
}

/// Postać do dziennika, nie dla użytkownika.
impl fmt::Display for ErrorInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:?}", self.code, self.params)
    }
}

impl From<ConfigError> for ErrorInfo {
    fn from(err: ConfigError) -> Self {
        match err {
            ConfigError::Read { path, source } => Self::new("config_read")
                .with("path", path.display())
                .with("detail", source),
            ConfigError::Write { path, source } => Self::new("config_write")
                .with("path", path.display())
                .with("detail", source),
            ConfigError::Parse { path, source } => Self::new("config_damaged")
                .with("path", path.display())
                .with("detail", source),
            ConfigError::Serialize(source) => Self::new("serialize").with("detail", source),
        }
    }
}

impl From<FfmpegError> for ErrorInfo {
    fn from(err: FfmpegError) -> Self {
        match err {
            FfmpegError::NotInstalled => Self::new("ffmpeg_missing"),
            FfmpegError::Io(source) => Self::new("ffmpeg_io").with("detail", source),
            FfmpegError::InvalidConfig(setting) => match setting {
                InvalidSetting::Resolution(value) => {
                    Self::new("invalid_resolution").with("value", value)
                }
                InvalidSetting::Fps(value) => Self::new("invalid_fps").with("value", value),
                InvalidSetting::Encoder(value) => Self::new("invalid_encoder").with("value", value),
            },
            FfmpegError::InvalidRange { start_sec, end_sec } => Self::new("invalid_range")
                .with("start", start_sec)
                .with("end", end_sec),
            FfmpegError::SourceUnreadable { path, source } => Self::new("source_unreadable")
                .with("path", path.display())
                .with("detail", source),
            FfmpegError::OutputIsSource => Self::new("output_is_source"),
            FfmpegError::EmptyResult => Self::new("empty_result"),
            FfmpegError::Failed(detail) => Self::new("ffmpeg_failed").with("detail", detail),
            FfmpegError::StartTimeout => Self::new("ffmpeg_start_timeout"),
            FfmpegError::StopTimeout => Self::new("ffmpeg_stop_timeout"),
        }
    }
}

impl From<LibraryError> for ErrorInfo {
    fn from(err: LibraryError) -> Self {
        match err {
            LibraryError::InvalidId(id) => Self::new("invalid_id").with("id", id),
            LibraryError::MatchNotFound(id) => Self::new("match_not_found").with("id", id),
            LibraryError::FileNotFound(file) => Self::new("file_not_found").with("file", file),
            LibraryError::IncompleteReplay(file) => {
                Self::new("incomplete_replay").with("file", file)
            }
            LibraryError::ActionOutsideReplays(_) => Self::new("action_outside_replays"),
            LibraryError::Io { path, source } => Self::new("file_access")
                .with("path", path.display())
                .with("detail", source),
            LibraryError::StarredNotMoved(source) => {
                let detail = match *source {
                    LibraryError::Io { path, source } => format!("{}: {source}", path.display()),
                    other => other.to_string(),
                };
                Self::new("starred_not_moved").with("detail", detail)
            }
            LibraryError::Serialize(source) => Self::new("serialize").with("detail", source),
            LibraryError::Ffmpeg(source) => source.into(),
        }
    }
}

impl From<SessionError> for ErrorInfo {
    fn from(err: SessionError) -> Self {
        match err {
            SessionError::Config(info) => info,
            SessionError::Ffmpeg(source) => source.into(),
            SessionError::Library(source) => source.into(),
        }
    }
}

impl From<RiotApiError> for ErrorInfo {
    fn from(err: RiotApiError) -> Self {
        match err {
            RiotApiError::Http(source) => Self::new("game_api").with("detail", source),
            RiotApiError::Parse(source) => Self::new("game_api").with("detail", source),
            RiotApiError::NoActivePlayer => Self::new("game_api").with("detail", "activePlayer"),
            RiotApiError::PlayerNotFound(name) => Self::new("game_api").with("detail", name),
        }
    }
}
