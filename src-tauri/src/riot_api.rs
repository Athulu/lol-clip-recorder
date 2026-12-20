//! Klient Riot Live Client Data API: parser, łączenie akcji i wykrywanie meczu.

use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::models::{ClipWindow, EventType, GameEvent};

pub const LIVE_CLIENT_URL: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";
pub const POLL_INTERVAL: Duration = Duration::from_millis(500);

/// Tyle kolejnych nieudanych odczytów kończy mecz, w którym nie było `GameEnd`.
const MAX_MISSED_POLLS: u32 = 10;

/// Riot nie wysyła zdarzeń użycia ulta, więc ich identyfikatory powstają z czasu gry
/// powyżej tej wartości. Nie kolidują z `EventID` i mieszczą się w `number` z JS.
const ULTIMATE_ID_BASE: u64 = 1 << 40;

#[derive(Debug)]
pub enum RiotApiError {
    Http(reqwest::Error),
    Parse(serde_json::Error),
    /// Brak aktywnego gracza, np. w powtórce lub w trybie widza.
    NoActivePlayer,
    /// Gracza nie ma na liście `allPlayers`, np. podczas ładowania gry.
    PlayerNotFound(String),
}

impl fmt::Display for RiotApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(source) => write!(f, "Błąd połączenia z API gry: {source}"),
            Self::Parse(source) => write!(f, "Niepoprawna odpowiedź API gry: {source}"),
            Self::NoActivePlayer => write!(f, "API gry nie podało aktywnego gracza"),
            Self::PlayerNotFound(name) => {
                write!(f, "Gracza {name} nie ma na liście uczestników meczu")
            }
        }
    }
}

impl std::error::Error for RiotApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Http(source) => Some(source),
            Self::Parse(source) => Some(source),
            Self::NoActivePlayer | Self::PlayerNotFound(_) => None,
        }
    }
}

/// Stan meczu odczytany z jednej odpowiedzi API.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedGameData {
    pub player_name: String,
    pub champion: String,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub game_time: f64,
    /// Zdarzenia z udziałem gracza od początku meczu.
    pub events: Vec<GameEvent>,
    /// Cooldown R do przekazania jako `prev_ult_cd` przy następnym odczycie.
    pub ult_cooldown: Option<f64>,
    pub game_ended: bool,
}

impl ParsedGameData {
    pub fn kda(&self) -> String {
        format!("{}/{}/{}", self.kills, self.deaths, self.assists)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGameData {
    #[serde(default)]
    active_player: Value,
    #[serde(default)]
    all_players: Vec<RawPlayer>,
    #[serde(default)]
    events: RawEvents,
    game_data: RawGameInfo,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPlayer {
    champion_name: String,
    #[serde(default)]
    riot_id: String,
    #[serde(default)]
    summoner_name: String,
    #[serde(default)]
    scores: RawScores,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawScores {
    kills: u32,
    deaths: u32,
    assists: u32,
}

#[derive(Default, Deserialize)]
struct RawEvents {
    /// Surowe wartości, aby jedno nietypowe zdarzenie nie unieważniło całej odpowiedzi.
    #[serde(rename = "Events", default)]
    list: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGameInfo {
    game_time: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawEvent {
    #[serde(rename = "EventID")]
    event_id: u64,
    event_name: String,
    event_time: f64,
    #[serde(default)]
    killer_name: String,
    #[serde(default)]
    victim_name: String,
    #[serde(default)]
    assisters: Vec<String>,
    #[serde(default)]
    dragon_type: String,
    #[serde(default)]
    stolen: String,
}

/// Porównuje nicki. Tag (`Nick#TAG`) liczy się tylko wtedy, gdy mają go obie strony,
/// bo zdarzenia podają zwykle sam nick.
fn same_player(a: &str, b: &str) -> bool {
    fn split(name: &str) -> (String, Option<String>) {
        match name.split_once('#') {
            Some((nick, tag)) => (nick.trim().to_lowercase(), Some(tag.trim().to_lowercase())),
            None => (name.trim().to_lowercase(), None),
        }
    }
    let ((nick_a, tag_a), (nick_b, tag_b)) = (split(a), split(b));
    !nick_a.is_empty() && nick_a == nick_b && (tag_a.is_none() || tag_b.is_none() || tag_a == tag_b)
}

fn active_player_name(active_player: &Value) -> Option<&str> {
    ["riotId", "summonerName"]
        .into_iter()
        .filter_map(|key| active_player.get(key)?.as_str())
        .find(|name| !name.trim().is_empty())
}

fn to_game_event(raw: &RawEvent, my_name: &str) -> Option<GameEvent> {
    let is_killer = same_player(&raw.killer_name, my_name);
    let is_assister = raw.assisters.iter().any(|name| same_player(name, my_name));
    let involved = is_killer || is_assister;
    let stolen = raw.stolen.eq_ignore_ascii_case("true");

    let (event_type, label) = match raw.event_name.as_str() {
        "ChampionKill" if same_player(&raw.victim_name, my_name) => (EventType::Death, "Śmierć"),
        "ChampionKill" if is_killer => (EventType::ChampionKill, "Kill"),
        "ChampionKill" if is_assister => (EventType::Assist, "Asysta"),
        "DragonKill" if involved && raw.dragon_type == "Elder" => (
            EventType::ElderKill,
            if stolen {
                "Steal Eldera!"
            } else {
                "Elder Dragon"
            },
        ),
        "DragonKill" if involved => (
            EventType::DragonKill,
            if stolen { "Steal Smoka!" } else { "Smok" },
        ),
        "BaronKill" if involved => (
            EventType::BaronKill,
            if stolen { "Steal Barona!" } else { "Baron" },
        ),
        "TurretKilled" if involved => (EventType::TurretKilled, "Wieża"),
        _ => return None,
    };
    Some(GameEvent {
        id: raw.event_id,
        time_sec: raw.event_time,
        event_type,
        stolen,
        label: label.to_string(),
    })
}

/// Wyciąga stan meczu z odpowiedzi `allgamedata`.
///
/// Pusty `my_name` oznacza gracza wskazanego przez `activePlayer`. `UltimateUsed` powstaje,
/// gdy `prev_ult_cd` wynosi 0, a bieżący cooldown R jest dodatni; `None` wyłącza wykrywanie.
///
/// Oficjalna dokumentacja nie wymienia cooldownu wśród pól `activePlayer.abilities.R`.
/// Gdy pola `cooldown` brakuje, `ult_cooldown` to `None` i zdarzenia ulta nie powstają.
pub fn parse_game_data(
    json_str: &str,
    my_name: &str,
    prev_ult_cd: Option<f64>,
) -> Result<ParsedGameData, RiotApiError> {
    let data: RawGameData = serde_json::from_str(json_str).map_err(RiotApiError::Parse)?;
    let my_name = if my_name.trim().is_empty() {
        active_player_name(&data.active_player).ok_or(RiotApiError::NoActivePlayer)?
    } else {
        my_name
    };
    let player = data
        .all_players
        .iter()
        .find(|p| same_player(&p.riot_id, my_name) || same_player(&p.summoner_name, my_name))
        .ok_or_else(|| RiotApiError::PlayerNotFound(my_name.to_string()))?;

    let raw_events: Vec<RawEvent> = data
        .events
        .list
        .into_iter()
        .filter_map(|event| serde_json::from_value(event).ok())
        .collect();
    let mut events: Vec<GameEvent> = raw_events
        .iter()
        .filter_map(|event| to_game_event(event, my_name))
        .collect();

    let game_time = data.game_data.game_time;
    let ult_cooldown = data
        .active_player
        .pointer("/abilities/R/cooldown")
        .and_then(Value::as_f64);
    if let (Some(prev), Some(current)) = (prev_ult_cd, ult_cooldown) {
        if prev <= 0.0 && current > 0.0 {
            events.push(GameEvent {
                id: ULTIMATE_ID_BASE + (game_time * 1000.0) as u64,
                time_sec: game_time,
                event_type: EventType::UltimateUsed,
                stolen: false,
                label: "Ult".to_string(),
            });
        }
    }

    Ok(ParsedGameData {
        player_name: my_name.to_string(),
        champion: player.champion_name.clone(),
        kills: player.scores.kills,
        deaths: player.scores.deaths,
        assists: player.scores.assists,
        game_time,
        events,
        ult_cooldown,
        game_ended: raw_events.iter().any(|e| e.event_name == "GameEnd"),
    })
}

/// Łączy zdarzenia w okna akcji. Zdarzenie dołącza do bieżącego okna, gdy jego własny klip
/// zacząłby się przed końcem tego okna albo najwyżej `merge_window_s` po nim. Kolejność
/// wejścia jest dowolna.
pub fn merge_events(
    events: &[GameEvent],
    before_s: u64,
    after_s: u64,
    merge_window_s: u64,
) -> Vec<ClipWindow> {
    let mut sorted = events.to_vec();
    sorted.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));

    let mut windows: Vec<ClipWindow> = Vec::new();
    for event in sorted {
        let start_sec = (event.time_sec - before_s as f64).max(0.0);
        let end_sec = event.time_sec + after_s as f64;
        match windows.last_mut() {
            // Plik zaczyna się na pełnej sekundzie, więc przerwa jest liczona od niej.
            Some(window) if start_sec.floor() <= window.end_sec + merge_window_s as f64 => {
                window.end_sec = end_sec;
                window.events.push(event);
            }
            _ => windows.push(ClipWindow {
                start_sec,
                end_sec,
                events: vec![event],
                ..ClipWindow::default()
            }),
        }
    }
    windows
}

/// Zdarzenie z chwilą, w której zaszło. Czas gry nie wystarcza, bo stoi na ekranie ładowania
/// i w trakcie pauzy, a nagranie trwa dalej.
#[derive(Debug, Clone, PartialEq)]
pub struct TimedEvent {
    pub happened: Instant,
    /// `time_sec` to czas gry.
    pub event: GameEvent,
}

/// Podsumowanie zakończonego meczu.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchSummary {
    pub player_name: String,
    pub champion: String,
    pub kda: String,
    /// Ostatni odczytany czas gry.
    pub game_time: f64,
    pub events: Vec<TimedEvent>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MatchSignal {
    /// Także wtedy, gdy aplikację włączono w trakcie meczu.
    Started {
        champion: String,
    },
    Ended(MatchSummary),
}

struct ActiveMatch {
    latest: ParsedGameData,
    seen_ids: HashSet<u64>,
    events: Vec<TimedEvent>,
    missed_polls: u32,
}

impl ActiveMatch {
    fn new(data: ParsedGameData, now: Instant) -> Self {
        let mut active = Self {
            latest: data.clone(),
            seen_ids: HashSet::new(),
            events: Vec::new(),
            missed_polls: 0,
        };
        active.update(data, now);
        active
    }

    /// API zwraca za każdym razem całą historię, więc zdarzenia są filtrowane po `EventID`.
    /// Chwila zdarzenia wynika z pierwszego odczytu, w którym się pojawiło.
    fn update(&mut self, data: ParsedGameData, now: Instant) {
        self.missed_polls = 0;
        for event in &data.events {
            if !self.seen_ids.insert(event.id) {
                continue;
            }
            let age = Duration::try_from_secs_f64(data.game_time - event.time_sec);
            // Chwili sprzed startu systemu nie da się zapisać, a nagranie i tak jej nie obejmuje.
            if let Some(happened) = now.checked_sub(age.unwrap_or_default()) {
                self.events.push(TimedEvent {
                    happened,
                    event: event.clone(),
                });
            }
        }
        self.latest = data;
    }

    fn into_summary(self) -> MatchSummary {
        MatchSummary {
            kda: self.latest.kda(),
            player_name: self.latest.player_name,
            champion: self.latest.champion,
            game_time: self.latest.game_time,
            events: self.events,
        }
    }
}

/// Wykrywa początek i koniec meczu na podstawie kolejnych odczytów, bez dostępu do sieci.
pub struct MatchTracker {
    track_ultimates: bool,
    active: Option<ActiveMatch>,
    /// Czas gry z poprzedniego odczytu bez trwającego meczu.
    waiting_time: Option<f64>,
}

impl MatchTracker {
    pub fn new(track_ultimates: bool) -> Self {
        Self {
            track_ultimates,
            active: None,
            waiting_time: None,
        }
    }

    /// Przetwarza odczyt z chwili `now`; `None` oznacza brak odpowiedzi API.
    pub fn observe(&mut self, response: Option<&str>, now: Instant) -> Option<MatchSignal> {
        let prev_ult_cd = self
            .active
            .as_ref()
            .filter(|_| self.track_ultimates)
            .and_then(|active| active.latest.ult_cooldown);
        let data = response.and_then(|json| parse_game_data(json, "", prev_ult_cd).ok());

        match (self.active.take(), data) {
            (None, Some(data)) if !data.game_ended => {
                // Na ekranie ładowania API już odpowiada, ale jego zegar stoi.
                let running = self.waiting_time.is_some_and(|time| data.game_time > time);
                if !running {
                    self.waiting_time = Some(data.game_time);
                    return None;
                }
                self.waiting_time = None;
                let signal = MatchSignal::Started {
                    champion: data.champion.clone(),
                };
                self.active = Some(ActiveMatch::new(data, now));
                Some(signal)
            }
            (None, _) => {
                self.waiting_time = None;
                None
            }
            (Some(mut active), Some(data)) => {
                let ended = data.game_ended;
                active.update(data, now);
                self.keep_or_end(active, ended)
            }
            (Some(mut active), None) => {
                active.missed_polls += 1;
                let ended = active.missed_polls >= MAX_MISSED_POLLS;
                self.keep_or_end(active, ended)
            }
        }
    }

    /// Kończy trwający mecz z tym, co dotąd zebrano, np. przy zamykaniu aplikacji.
    pub fn finish(&mut self) -> Option<MatchSignal> {
        let active = self.active.take()?;
        Some(MatchSignal::Ended(active.into_summary()))
    }

    fn keep_or_end(&mut self, active: ActiveMatch, ended: bool) -> Option<MatchSignal> {
        if ended {
            return Some(MatchSignal::Ended(active.into_summary()));
        }
        self.active = Some(active);
        None
    }
}

/// Klient HTTP wyłącznie dla lokalnego API gry, które używa certyfikatu spoza
/// systemowego magazynu. Nie używaj go do połączeń z internetem.
pub fn build_local_client() -> Result<reqwest::Client, RiotApiError> {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(RiotApiError::Http)
}

async fn fetch(client: &reqwest::Client, url: &str) -> Result<String, RiotApiError> {
    let response = client.get(url).send().await.map_err(RiotApiError::Http)?;
    let response = response.error_for_status().map_err(RiotApiError::Http)?;
    response.text().await.map_err(RiotApiError::Http)
}

/// Odpytuje API gry co [`POLL_INTERVAL`] i zgłasza początek oraz koniec meczu.
/// Działa, dopóki istnieje odbiorca `signals`.
pub async fn watch_matches(
    track_ultimates: bool,
    signals: mpsc::Sender<MatchSignal>,
) -> Result<(), RiotApiError> {
    watch_url(LIVE_CLIENT_URL, POLL_INTERVAL, track_ultimates, signals).await
}

/// Jak [`watch_matches`], ale po zakończeniu `shutdown` zgłasza jeszcze koniec
/// trwającego meczu i wraca.
pub async fn watch_matches_until(
    track_ultimates: bool,
    signals: mpsc::Sender<MatchSignal>,
    shutdown: impl Future<Output = ()>,
) -> Result<(), RiotApiError> {
    watch_url_until(
        LIVE_CLIENT_URL,
        POLL_INTERVAL,
        track_ultimates,
        signals,
        shutdown,
    )
    .await
}

async fn watch_url(
    url: &str,
    poll_interval: Duration,
    track_ultimates: bool,
    signals: mpsc::Sender<MatchSignal>,
) -> Result<(), RiotApiError> {
    let never = std::future::pending();
    watch_url_until(url, poll_interval, track_ultimates, signals, never).await
}

async fn watch_url_until(
    url: &str,
    poll_interval: Duration,
    track_ultimates: bool,
    signals: mpsc::Sender<MatchSignal>,
    shutdown: impl Future<Output = ()>,
) -> Result<(), RiotApiError> {
    let client = build_local_client()?;
    let mut tracker = MatchTracker::new(track_ultimates);
    tokio::select! {
        _ = poll(&client, url, poll_interval, &mut tracker, &signals) => return Ok(()),
        _ = shutdown => {}
    }
    if let Some(signal) = tracker.finish() {
        // Błąd oznacza brak odbiorcy, więc nie ma już komu zgłosić końca meczu.
        let _ = signals.send(signal).await;
    }
    Ok(())
}

/// Odpytuje API, dopóki istnieje odbiorca sygnałów.
async fn poll(
    client: &reqwest::Client,
    url: &str,
    poll_interval: Duration,
    tracker: &mut MatchTracker,
    signals: &mpsc::Sender<MatchSignal>,
) {
    let mut interval = tokio::time::interval(poll_interval);
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = signals.closed() => return,
            _ = interval.tick() => {}
        }
        // Brak odpowiedzi to normalny stan, gdy gra nie jest uruchomiona.
        let response = fetch(client, url).await.ok();
        if let Some(signal) = tracker.observe(response.as_deref(), Instant::now()) {
            if signals.send(signal).await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const ME: &str = "Królik";

    fn game(game_time: f64, ult_cd: Option<f64>, events: Value) -> String {
        let mut ult = json!({ "abilityLevel": 1, "id": "AhriR" });
        if let Some(cooldown) = ult_cd {
            ult["cooldown"] = json!(cooldown);
        }
        json!({
            "activePlayer": {
                "riotId": "Królik#EUNE",
                "summonerName": "Królik#EUNE",
                "abilities": { "R": ult }
            },
            "allPlayers": [
                {
                    "championName": "Zed", "riotId": "Wróg#EUW", "summonerName": "Wróg#EUW",
                    "scores": { "kills": 1, "deaths": 1, "assists": 0 }
                },
                {
                    "championName": "Ahri", "riotId": "Królik#EUNE", "summonerName": "Królik#EUNE",
                    "scores": { "kills": 7, "deaths": 2, "assists": 9 }
                }
            ],
            "events": { "Events": events },
            "gameData": { "gameTime": game_time }
        })
        .to_string()
    }

    fn kill(id: u64, time: f64) -> Value {
        json!({
            "EventID": id, "EventName": "ChampionKill", "EventTime": time,
            "KillerName": ME, "VictimName": "Wróg", "Assisters": []
        })
    }

    fn game_end(id: u64) -> Value {
        json!({ "EventID": id, "EventName": "GameEnd", "EventTime": 1800.0, "Result": "Win" })
    }

    fn event_at(id: u64, time_sec: f64) -> GameEvent {
        GameEvent {
            id,
            time_sec,
            event_type: EventType::ChampionKill,
            stolen: false,
            label: "Kill".to_string(),
        }
    }

    /// Odczyt w testach, które nie sprawdzają chwil zdarzeń.
    fn observe(tracker: &mut MatchTracker, response: Option<&str>) -> Option<MatchSignal> {
        tracker.observe(response, Instant::now())
    }

    fn game_events(summary: MatchSummary) -> Vec<GameEvent> {
        summary.events.into_iter().map(|e| e.event).collect()
    }

    fn bounds(windows: &[ClipWindow]) -> Vec<(f64, f64, usize)> {
        windows
            .iter()
            .map(|w| (w.start_sec, w.end_sec, w.events.len()))
            .collect()
    }

    #[test]
    fn parses_player_and_own_events() {
        let json = game(
            1900.0,
            Some(90.0),
            json!([
                { "EventID": 0, "EventName": "GameStart", "EventTime": 0.0 },
                kill(1, 100.0),
                { "EventID": 2, "EventName": "ChampionKill", "EventTime": 200.0,
                  "KillerName": "Sojusznik", "VictimName": "Wróg", "Assisters": [ME] },
                { "EventID": 3, "EventName": "ChampionKill", "EventTime": 300.0,
                  "KillerName": "Wróg", "VictimName": ME, "Assisters": [] },
                { "EventID": 4, "EventName": "DragonKill", "EventTime": 400.0,
                  "DragonType": "Earth", "Stolen": "False", "KillerName": "Sojusznik", "Assisters": [ME] },
                { "EventID": 5, "EventName": "TurretKilled", "EventTime": 500.0,
                  "TurretKilled": "Turret_T2_L_03_A", "KillerName": ME, "Assisters": [] },
                { "EventID": 6, "EventName": "BaronKill", "EventTime": 1500.0,
                  "Stolen": "True", "KillerName": ME, "Assisters": [] },
                { "EventID": 7, "EventName": "DragonKill", "EventTime": 1800.0,
                  "DragonType": "Elder", "Stolen": "False", "KillerName": ME, "Assisters": [] }
            ]),
        );

        let data = parse_game_data(&json, ME, Some(0.0)).unwrap();

        assert_eq!(data.player_name, ME);
        assert_eq!(data.champion, "Ahri");
        assert_eq!(data.kda(), "7/2/9");
        assert_eq!(data.ult_cooldown, Some(90.0));
        assert!(!data.game_ended);
        let summary: Vec<_> = data
            .events
            .iter()
            .map(|e| (e.time_sec, e.event_type, e.stolen, e.label.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                (100.0, EventType::ChampionKill, false, "Kill"),
                (200.0, EventType::Assist, false, "Asysta"),
                (300.0, EventType::Death, false, "Śmierć"),
                (400.0, EventType::DragonKill, false, "Smok"),
                (500.0, EventType::TurretKilled, false, "Wieża"),
                (1500.0, EventType::BaronKill, true, "Steal Barona!"),
                (1800.0, EventType::ElderKill, false, "Elder Dragon"),
                (1900.0, EventType::UltimateUsed, false, "Ult"),
            ]
        );
    }

    #[test]
    fn ignores_foreign_and_malformed_events() {
        let json = game(
            600.0,
            None,
            json!([
                { "EventID": 1, "EventName": "BaronKill", "EventTime": 10.0,
                  "Stolen": "True", "KillerName": "Wróg", "Assisters": [] },
                { "EventID": 2, "EventName": "TurretKilled", "EventTime": 20.0,
                  "KillerName": "Minion_T100L1S01N0001", "Assisters": [] },
                { "EventName": "ChampionKill", "KillerName": ME },
                kill(4, 40.0)
            ]),
        );
        let data = parse_game_data(&json, "", None).unwrap();
        assert_eq!(data.events, [event_at(4, 40.0)]);
    }

    #[test]
    fn ultimate_needs_jump_from_zero() {
        let uses = |prev, current| {
            parse_game_data(&game(60.0, current, json!([])), "", prev)
                .unwrap()
                .events
                .len()
        };
        assert_eq!(uses(Some(0.0), Some(100.0)), 1);
        assert_eq!(uses(Some(100.0), Some(99.5)), 0);
        assert_eq!(uses(Some(0.0), Some(0.0)), 0);
        assert_eq!(uses(None, Some(100.0)), 0);
        assert_eq!(uses(Some(0.0), None), 0);
    }

    #[test]
    fn tags_are_compared_only_when_both_present() {
        assert!(same_player("Królik#EUNE", "królik"));
        assert!(!same_player("Królik#EUNE", "Królik#EUW"));
        assert!(!same_player("", ""));
    }

    #[test]
    fn reports_unusable_responses() {
        assert!(matches!(
            parse_game_data("{", "", None),
            Err(RiotApiError::Parse(_))
        ));
        assert!(matches!(
            parse_game_data(&game(1.0, None, json!([])), "Obcy", None),
            Err(RiotApiError::PlayerNotFound(_))
        ));
        let replay = json!({
            "activePlayer": { "error": "Spectator mode" },
            "gameData": { "gameTime": 5.0 }
        });
        assert!(matches!(
            parse_game_data(&replay.to_string(), "", None),
            Err(RiotApiError::NoActivePlayer)
        ));
    }

    #[test]
    fn close_events_form_one_window() {
        let events = [event_at(2, 115.0), event_at(1, 100.0), event_at(3, 135.0)];
        let windows = merge_events(&events, 15, 10, 10);
        assert_eq!(bounds(&windows), [(85.0, 145.0, 3)]);
        assert_eq!(windows[0].events[0].id, 1);
    }

    #[test]
    fn distant_events_stay_separate() {
        let windows = merge_events(&[event_at(1, 100.0), event_at(2, 200.0)], 15, 10, 10);
        assert_eq!(bounds(&windows), [(85.0, 110.0, 1), (185.0, 210.0, 1)]);
    }

    #[test]
    fn merge_window_boundary_and_start_clamp() {
        // Pierwsze okno kończy się w 15 s, więc klip zaczynający się do 25 s jest dołączany.
        let at = |second| merge_events(&[event_at(1, 5.0), event_at(2, second)], 15, 10, 10);
        assert_eq!(bounds(&at(40.0)), [(0.0, 50.0, 2)]);
        assert_eq!(bounds(&at(41.0)), [(0.0, 15.0, 1), (26.0, 51.0, 1)]);
        assert!(merge_events(&[], 15, 10, 10).is_empty());
    }

    #[test]
    fn overlapping_clips_join_even_without_allowed_gap() {
        let at = |second| merge_events(&[event_at(1, 100.0), event_at(2, second)], 15, 10, 0);
        // Pierwszy klip kończy się w 110 s, a plik drugiego zaczyna się na pełnej sekundzie.
        assert_eq!(bounds(&at(124.0)), [(85.0, 134.0, 2)]);
        assert_eq!(bounds(&at(125.9)), [(85.0, 135.9, 2)]);
        assert_eq!(bounds(&at(126.0)), [(85.0, 110.0, 1), (111.0, 136.0, 1)]);
    }

    #[test]
    fn every_event_has_full_margins_in_exactly_one_window() {
        // Powtarzalny ciąg nieregularnych odstępów od 0 do 59,9 s.
        let mut seed = 7_u64;
        let mut time = 0.0;
        let events: Vec<GameEvent> = (1..=400)
            .map(|id| {
                seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
                time += (seed / 65_536 % 600) as f64 / 10.0;
                event_at(id, time)
            })
            .collect();
        for gap in [0, 5, 10] {
            let windows = merge_events(&events, 15, 10, gap);
            assert_eq!(windows.iter().map(|w| w.events.len()).sum::<usize>(), 400);
            for window in &windows {
                for event in &window.events {
                    assert!(window.start_sec <= (event.time_sec - 15.0).max(0.0));
                    assert!(window.end_sec >= event.time_sec + 10.0);
                }
            }
            for pair in windows.windows(2) {
                assert!(pair[1].start_sec.floor() > pair[0].end_sec + gap as f64);
            }
        }
    }

    #[test]
    fn tracker_deduplicates_by_event_id_and_ends_once() {
        let mut tracker = MatchTracker::new(true);
        assert_eq!(observe(&mut tracker, None), None);
        assert_eq!(
            observe(&mut tracker, Some(&game(0.0, Some(0.0), json!([])))),
            None
        );
        assert_eq!(
            observe(
                &mut tracker,
                Some(&game(100.5, Some(0.0), json!([kill(1, 100.0)])))
            ),
            Some(MatchSignal::Started {
                champion: "Ahri".to_string()
            })
        );
        let both = json!([kill(1, 100.0), kill(2, 101.0)]);
        assert_eq!(
            observe(&mut tracker, Some(&game(101.0, Some(80.0), both.clone()))),
            None
        );
        assert_eq!(
            observe(&mut tracker, Some(&game(101.5, Some(79.5), both))),
            None
        );

        let last = game(
            1800.0,
            Some(0.0),
            json!([kill(1, 100.0), kill(2, 101.0), game_end(3)]),
        );
        let Some(MatchSignal::Ended(summary)) = observe(&mut tracker, Some(&last)) else {
            panic!("mecz powinien się zakończyć");
        };
        assert_eq!(summary.kda, "7/2/9");
        assert_eq!(summary.game_time, 1800.0);
        let types: Vec<_> = summary.events.iter().map(|e| e.event.event_type).collect();
        assert_eq!(
            types,
            [
                EventType::ChampionKill,
                EventType::ChampionKill,
                EventType::UltimateUsed
            ]
        );
        // Ekran końcowy nadal odpowiada, ale nie może rozpocząć kolejnego meczu.
        assert_eq!(observe(&mut tracker, Some(&last)), None);
    }

    #[test]
    fn events_keep_real_moments_when_the_game_clock_stops() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs_f64(seconds);
        let mut tracker = MatchTracker::new(false);
        // Ekran ładowania: API odpowiada, ale zegar stoi.
        for second in [0.0, 30.0, 76.0] {
            let loading = game(0.02, None, json!([]));
            assert_eq!(tracker.observe(Some(&loading), after(second)), None);
        }
        let first = game(1.0, None, json!([]));
        let signal = tracker.observe(Some(&first), after(77.0));
        assert!(matches!(signal, Some(MatchSignal::Started { .. })));

        let fight = game(100.5, None, json!([kill(1, 100.0)]));
        tracker.observe(Some(&fight), after(176.5));
        // Minuta pauzy: zegar stoi, a czas płynie.
        let last = game(
            120.5,
            None,
            json!([kill(1, 100.0), kill(2, 120.0), game_end(3)]),
        );
        let Some(MatchSignal::Ended(summary)) = tracker.observe(Some(&last), after(256.5)) else {
            panic!("mecz powinien się zakończyć");
        };
        let moments: Vec<_> = summary.events.iter().map(|e| e.happened - start).collect();
        assert_eq!(moments, [176, 256].map(Duration::from_secs));
    }

    #[test]
    fn tracker_can_ignore_ultimates() {
        let mut tracker = MatchTracker::new(false);
        observe(&mut tracker, Some(&game(9.5, Some(0.0), json!([]))));
        observe(&mut tracker, Some(&game(10.0, Some(0.0), json!([]))));
        observe(&mut tracker, Some(&game(10.5, Some(90.0), json!([]))));
        let end = observe(
            &mut tracker,
            Some(&game(11.0, Some(89.5), json!([game_end(1)]))),
        );
        assert!(matches!(end, Some(MatchSignal::Ended(s)) if s.events.is_empty()));
    }

    #[test]
    fn tracker_survives_short_gap_but_ends_after_long_one() {
        let mut tracker = MatchTracker::new(true);
        let running = game(10.0, None, json!([]));
        observe(&mut tracker, Some(&game(9.5, None, json!([]))));
        assert!(observe(&mut tracker, Some(&running)).is_some());
        for _ in 1..MAX_MISSED_POLLS {
            assert_eq!(observe(&mut tracker, None), None);
        }
        assert_eq!(observe(&mut tracker, Some(&running)), None);
        for _ in 1..MAX_MISSED_POLLS {
            assert_eq!(observe(&mut tracker, None), None);
        }
        assert!(matches!(
            observe(&mut tracker, None),
            Some(MatchSignal::Ended(_))
        ));
    }

    #[tokio::test]
    async fn watcher_reports_start_and_end_over_http() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let responses = [
                ("404 Not Found", String::new()),
                ("200 OK", game(9.5, None, json!([kill(1, 9.0)]))),
                ("200 OK", game(10.0, None, json!([kill(1, 9.0)]))),
                (
                    "200 OK",
                    game(20.0, None, json!([kill(1, 9.0), game_end(2)])),
                ),
            ];
            for (status, body) in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 2048];
                let _ = socket.read(&mut request).await.unwrap();
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });

        let (tx, mut rx) = mpsc::channel(4);
        let watcher =
            tokio::spawn(async move { watch_url(&url, Duration::from_millis(5), true, tx).await });

        let scenario = async {
            assert!(matches!(rx.recv().await, Some(MatchSignal::Started { .. })));
            let Some(MatchSignal::Ended(summary)) = rx.recv().await else {
                panic!("oczekiwano końca meczu");
            };
            assert_eq!(game_events(summary), [event_at(1, 9.0)]);
            drop(rx);
            watcher.await.unwrap().unwrap();
        };
        tokio::time::timeout(Duration::from_secs(20), scenario)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn shutdown_ends_the_running_match() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            for time in [9.5, 10.0] {
                let body = game(time, None, json!([kill(1, 9.0)]));
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0; 2048];
                let _ = socket.read(&mut request).await.unwrap();
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        });

        let (tx, mut rx) = mpsc::channel(4);
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let watcher = tokio::spawn(async move {
            let shutdown = async { drop(stop_rx.await) };
            watch_url_until(&url, Duration::from_millis(5), true, tx, shutdown).await
        });

        let scenario = async {
            assert!(matches!(rx.recv().await, Some(MatchSignal::Started { .. })));
            stop_tx.send(()).unwrap();
            let Some(MatchSignal::Ended(summary)) = rx.recv().await else {
                panic!("oczekiwano końca meczu");
            };
            assert_eq!(game_events(summary), [event_at(1, 9.0)]);
            assert_eq!(rx.recv().await, None);
            watcher.await.unwrap().unwrap();
        };
        tokio::time::timeout(Duration::from_secs(20), scenario)
            .await
            .unwrap();
    }
}
