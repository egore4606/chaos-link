use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::effects::{all_effect_definitions, clean_message, definition_for};
use crate::guard::ConnectionGuard;
use crate::models::{
    BlockEntry, BuySettings, EffectConfig, EffectConfigPatch, EffectId, EffectView, GuestInfo,
    JournalEntry,
};
use crate::{DEFAULT_EXECUTION_LEAD_MS, MAX_CONTROLLERS, MAX_JOURNAL_ENTRIES, MAX_SNAPSHOT_EVENTS};

/// JavaScript `Number.MAX_SAFE_INTEGER`: finite, positive, and round-trips losslessly through JSON.
pub const PERMANENT_BLOCK_UNTIL: i64 = 9_007_199_254_740_991;

/// Outbound message delivered to a connected WebSocket guest.
#[derive(Debug, Clone)]
pub enum OutboundWsMessage {
    Text(Arc<str>),
    Close { code: u16, reason: String },
}

/// Trigger request accepted atomically by [`RoomCoordinator`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedTrigger {
    pub event_id: String,
    pub effect_id: EffectId,
    pub actor: String,
    pub duration_ms: u64,
    pub seed: i32,
    pub execute_at: i64,
    /// What the friend wrote, only for the `message` effect.
    pub text: Option<String>,
    /// What the friend picked, only for the `special_buy` effect.
    pub items: Vec<u8>,
}

/// What the host can do from a phone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AdminCommand {
    Pause {
        paused: bool,
    },
    Stop,
    Block {
        user_id: String,
        seconds: i32,
    },
    Unblock {
        block_id: String,
    },
    Effect {
        effect_id: EffectId,
        #[serde(flatten)]
        patch: EffectConfigPatch,
    },
}

/// Something the host should know while playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HostWarning {
    /// Windows ignores our key presses.
    GameIsElevated,
    /// Nothing can be drawn over the game.
    ExclusiveFullscreen,
}

/// Trigger rejection details sent back to the guest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedTrigger {
    pub effect_id: String,
    pub code: &'static str,
    pub message: &'static str,
}

#[derive(Debug, Clone)]
struct ConnectedGuest {
    id: String,
    name: String,
    address: Option<String>,
    joined_at: i64,
    last_action_at: Option<i64>,
    last_action_effect_id: Option<EffectId>,
    is_admin: bool,
    tx: mpsc::Sender<OutboundWsMessage>,
}

#[derive(Debug, Clone)]
struct BlockRecord {
    id: String,
    name: String,
    name_key: String,
    address: Option<String>,
    until: i64,
}

#[derive(Debug)]
struct InnerState {
    local_room: String,
    guest_password: String,
    /// Empty until the app sets one: then nobody can connect as the host.
    admin_password: String,
    invitation_url: Option<String>,
    warning: Option<HostWarning>,
    execution_lead_ms: i64,
    paused: bool,
    effects: BTreeMap<EffectId, EffectConfig>,
    cooldowns: HashMap<EffectId, i64>,
    active_until: HashMap<EffectId, i64>,
    guests: HashMap<String, ConnectedGuest>,
    blocked_names: HashMap<String, i64>,
    blocked_addresses: HashMap<String, i64>,
    block_records: Vec<BlockRecord>,
    journal: VecDeque<JournalEntry>,
}

/// Wire snapshot sent over WebSocket to connected guests (compatible with `chaos-link-web`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsSnapshot {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub room_code: String,
    pub paused: bool,
    pub agent_connected: bool,
    pub controllers: Vec<WsController>,
    pub server_time: i64,
    pub effects: Vec<WsEffect>,
    pub events: Vec<JournalEntry>,
    /// Only in the copy that goes to the host's phone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin: Option<WsAdmin>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsAdmin {
    pub effects: Vec<EffectView>,
    pub blocks: Vec<BlockEntry>,
    pub invitation_url: Option<String>,
    pub warning: Option<HostWarning>,
}

type Target = (mpsc::Sender<OutboundWsMessage>, bool);

/// The same moment for guests and, if the host is connected, for the host.
struct Snapshots {
    guests: WsSnapshot,
    host: Option<WsSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsController {
    pub id: String,
    pub name: String,
    pub role: &'static str,
    pub blocked_until: i64,
    pub blocked_permanently: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsEffect {
    pub id: EffectId,
    pub label: String,
    pub category: String,
    pub icon: String,
    pub cooldown_seconds: u32,
    pub duration_seconds: u32,
    pub next_available_at: i64,
    pub active_until: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WsEffectTriggered<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    event_id: &'a str,
    effect_id: EffectId,
    actor: &'a str,
    execute_at: i64,
}

/// Thread-safe coordinator for a single Chaos Link room.
#[derive(Debug)]
pub struct RoomCoordinator {
    inner: Mutex<InnerState>,
}

impl RoomCoordinator {
    pub fn new(
        local_room: String,
        guest_password: String,
        effects: BTreeMap<EffectId, EffectConfig>,
    ) -> Self {
        Self::with_lead_ms(
            local_room,
            guest_password,
            effects,
            DEFAULT_EXECUTION_LEAD_MS,
        )
    }

    pub fn with_lead_ms(
        local_room: String,
        guest_password: String,
        mut effects: BTreeMap<EffectId, EffectConfig>,
        execution_lead_ms: i64,
    ) -> Self {
        for def in all_effect_definitions() {
            effects.entry(def.id).or_insert(EffectConfig {
                enabled: true,
                cooldown_seconds: def.default_cooldown_seconds,
                duration_seconds: def.default_duration_seconds,
            });
        }
        Self {
            inner: Mutex::new(InnerState {
                local_room: local_room.trim().to_ascii_uppercase(),
                guest_password,
                admin_password: String::new(),
                invitation_url: None,
                warning: None,
                execution_lead_ms,
                paused: false,
                effects,
                cooldowns: HashMap::new(),
                active_until: HashMap::new(),
                guests: HashMap::new(),
                blocked_names: HashMap::new(),
                blocked_addresses: HashMap::new(),
                block_records: Vec::new(),
                journal: VecDeque::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, InnerState> {
        match self.inner.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub fn local_room(&self) -> String {
        self.lock().local_room.clone()
    }

    pub fn is_paused(&self) -> bool {
        self.lock().paused
    }

    pub fn controller_count(&self) -> usize {
        self.lock().guests.len()
    }

    /// Checks the password for a role. Guests and the host have different ones.
    pub fn can_connect(&self, room: &str, role: &str, token: &str) -> bool {
        let state = self.lock();
        if !room.trim().eq_ignore_ascii_case(&state.local_room) {
            return false;
        }
        match role {
            _ if role.eq_ignore_ascii_case("controller") => {
                ConnectionGuard::secret_equals(token, &state.guest_password)
            }
            "admin" => {
                state.admin_password.len() >= 16
                    && ConnectionGuard::secret_equals(token, &state.admin_password)
            }
            _ => false,
        }
    }

    /// Sets the host's password and disconnects phones that used the old one.
    pub fn set_admin_password(&self, password: String, now_ms: i64) {
        let gone = {
            let mut state = self.lock();
            if state.admin_password == password {
                return;
            }
            state.admin_password = password;
            Self::take_guests(&mut state, |guest| guest.is_admin)
        };
        Self::close_all(&gone, 1008, "Password changed");
        self.refresh(now_ms);
    }

    /// Tells the host's phone about the invitation and problems on the PC.
    pub fn set_host_info(
        &self,
        invitation_url: Option<String>,
        warning: Option<HostWarning>,
        now_ms: i64,
    ) {
        {
            let mut state = self.lock();
            if state.invitation_url == invitation_url && state.warning == warning {
                return;
            }
            state.invitation_url = invitation_url;
            state.warning = warning;
            if !state.guests.values().any(|guest| guest.is_admin) {
                return;
            }
        }
        self.refresh(now_ms);
    }

    fn refresh(&self, now_ms: i64) {
        let (targets, snapshot) = {
            let state = self.lock();
            (
                Self::targets_locked(&state),
                Self::snapshots_locked(&state, now_ms),
            )
        };
        Self::broadcast(&targets, &snapshot);
    }

    fn take_guests(
        state: &mut InnerState,
        leaves: impl Fn(&ConnectedGuest) -> bool,
    ) -> Vec<mpsc::Sender<OutboundWsMessage>> {
        let ids: Vec<String> = state
            .guests
            .values()
            .filter(|guest| leaves(guest))
            .map(|guest| guest.id.clone())
            .collect();
        ids.iter()
            .filter_map(|id| state.guests.remove(id))
            .map(|guest| guest.tx)
            .collect()
    }

    fn close_all(targets: &[mpsc::Sender<OutboundWsMessage>], code: u16, reason: &str) {
        for tx in targets {
            let _ = tx.try_send(OutboundWsMessage::Close {
                code,
                reason: reason.to_string(),
            });
        }
    }

    /// Attempts to register a connected guest. Returns `None` if the room is at capacity (60).
    pub fn add_guest(
        &self,
        name: String,
        address: Option<String>,
        tx: mpsc::Sender<OutboundWsMessage>,
        now_ms: i64,
    ) -> Option<String> {
        self.add_connection(name, address, tx, false, now_ms)
    }

    /// Registers a guest or the host's phone. The host gets in even if the room is full.
    pub fn add_connection(
        &self,
        name: String,
        address: Option<String>,
        tx: mpsc::Sender<OutboundWsMessage>,
        is_admin: bool,
        now_ms: i64,
    ) -> Option<String> {
        let (guest_id, targets, snapshot) = {
            let mut state = self.lock();
            if !is_admin && state.guests.len() >= MAX_CONTROLLERS {
                return None;
            }
            let id = Uuid::new_v4().simple().to_string();
            state.guests.insert(
                id.clone(),
                ConnectedGuest {
                    id: id.clone(),
                    name,
                    address,
                    joined_at: now_ms,
                    last_action_at: None,
                    last_action_effect_id: None,
                    is_admin,
                    tx,
                },
            );
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (id, targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
        Some(guest_id)
    }

    pub fn remove_guest(&self, guest_id: &str, now_ms: i64) {
        let (targets, snapshot) = {
            let mut state = self.lock();
            if state.guests.remove(guest_id).is_none() {
                return;
            }
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
    }

    /// Atomically checks room/guest/effect constraints and accepts or rejects a trigger.
    pub fn trigger_by_guest(
        &self,
        guest_id: &str,
        raw_effect_id: &str,
        now_ms: i64,
    ) -> Result<AcceptedTrigger, RejectedTrigger> {
        self.trigger_with_text(guest_id, raw_effect_id, None, now_ms)
    }

    /// Like [`Self::trigger_by_guest`], with the text for the `message` effect.
    pub fn trigger_with_text(
        &self,
        guest_id: &str,
        raw_effect_id: &str,
        raw_text: Option<&str>,
        now_ms: i64,
    ) -> Result<AcceptedTrigger, RejectedTrigger> {
        self.trigger(guest_id, raw_effect_id, raw_text, &[], now_ms)
    }

    /// Like [`Self::trigger_with_text`], with the items for the `special_buy` effect.
    pub fn trigger(
        &self,
        guest_id: &str,
        raw_effect_id: &str,
        raw_text: Option<&str>,
        raw_items: &[u8],
        now_ms: i64,
    ) -> Result<AcceptedTrigger, RejectedTrigger> {
        let Some(effect_id) = EffectId::parse(raw_effect_id) else {
            return Err(RejectedTrigger {
                effect_id: raw_effect_id.to_string(),
                code: "unknown_effect",
                message: "Неизвестный эффект",
            });
        };

        let text = match effect_id {
            EffectId::Message => match raw_text.and_then(clean_message) {
                Some(text) => Some(text),
                None => {
                    return Err(RejectedTrigger {
                        effect_id: effect_id.as_str().to_string(),
                        code: "text_required",
                        message: "Напишите текст",
                    })
                }
            },
            _ => None,
        };
        let items = if effect_id == EffectId::SpecialBuy {
            BuySettings::clean_order(raw_items)
        } else {
            Vec::new()
        };
        if effect_id == EffectId::SpecialBuy && items.is_empty() {
            return Err(RejectedTrigger {
                effect_id: effect_id.as_str().to_string(),
                code: "items_required",
                message: "Выберите, что купить",
            });
        }
        let def = definition_for(effect_id);
        let (accepted, targets, snapshot) = {
            let mut state = self.lock();
            let Some(guest) = state.guests.get(guest_id).cloned() else {
                return Err(RejectedTrigger {
                    effect_id: raw_effect_id.to_string(),
                    code: "user_not_found",
                    message: "Подключение закрыто",
                });
            };
            let config = state
                .effects
                .get(&effect_id)
                .cloned()
                .unwrap_or(EffectConfig {
                    enabled: true,
                    cooldown_seconds: def.default_cooldown_seconds,
                    duration_seconds: def.default_duration_seconds,
                });
            if !config.enabled {
                return Err(RejectedTrigger {
                    effect_id: effect_id.as_str().to_string(),
                    code: "effect_disabled",
                    message: "Эффект отключён хозяином",
                });
            }
            if state.paused {
                return Err(RejectedTrigger {
                    effect_id: effect_id.as_str().to_string(),
                    code: "paused",
                    message: "Система на паузе",
                });
            }
            if Self::blocked_until_locked(&state, &guest) > now_ms {
                return Err(RejectedTrigger {
                    effect_id: effect_id.as_str().to_string(),
                    code: "user_blocked",
                    message: "Администратор заблокировал ваши команды",
                });
            }
            if state.cooldowns.get(&effect_id).copied().unwrap_or(0) > now_ms {
                return Err(RejectedTrigger {
                    effect_id: effect_id.as_str().to_string(),
                    code: "cooldown",
                    message: "Общий кулдаун ещё активен",
                });
            }

            let event_id = Uuid::new_v4().simple().to_string();
            let execute_at = now_ms + state.execution_lead_ms;
            let next_available_at = now_ms + i64::from(config.cooldown_seconds) * 1000;
            state.cooldowns.insert(effect_id, next_available_at);
            if config.duration_seconds > 0 {
                state.active_until.insert(
                    effect_id,
                    execute_at + i64::from(config.duration_seconds) * 1000,
                );
            }
            if let Some(g) = state.guests.get_mut(guest_id) {
                g.last_action_at = Some(now_ms);
                g.last_action_effect_id = Some(effect_id);
            }
            let seed: i32 = rand::thread_rng().gen_range(1..=i32::MAX);
            Self::push_journal_locked(
                &mut state,
                JournalEntry {
                    event_id: event_id.clone(),
                    timestamp: now_ms,
                    actor: guest.name.clone(),
                    effect_id: effect_id.as_str().to_string(),
                    effect_label: match &text {
                        Some(text) => format!("{}: {text}", def.default_label),
                        None => def.default_label.clone(),
                    },
                    status: "sent".to_string(),
                    detail: "Отправлено на игровой ПК".to_string(),
                },
            );
            let accepted = AcceptedTrigger {
                event_id,
                effect_id,
                actor: guest.name,
                duration_ms: u64::from(config.duration_seconds) * 1000,
                seed,
                execute_at,
                text,
                items,
            };
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (accepted, targets, snapshot)
        };

        let triggered_msg = WsEffectTriggered {
            kind: "effectTriggered",
            event_id: &accepted.event_id,
            effect_id: accepted.effect_id,
            actor: &accepted.actor,
            execute_at: accepted.execute_at,
        };
        let everybody: Vec<_> = targets.iter().map(|(tx, _)| tx.clone()).collect();
        Self::broadcast_json(&everybody, &triggered_msg);
        Self::broadcast(&targets, &snapshot);
        Ok(accepted)
    }

    /// Records the execution result of an effect (triggered by guest or host test).
    pub fn record_effect_result(
        &self,
        event_id: &str,
        effect_id: EffectId,
        status: &str,
        detail: String,
        now_ms: i64,
    ) {
        let (targets, snapshot) = {
            let mut state = self.lock();
            if let Some(entry) = state.journal.iter_mut().find(|e| e.event_id == event_id) {
                entry.status = status.to_string();
                entry.detail = detail;
            }
            if status != "executed" {
                state.active_until.remove(&effect_id);
            }
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
    }

    /// Appends a local host/system event to the journal (e.g. test effect, emergency stop).
    pub fn record_local_event(&self, entry: JournalEntry, now_ms: i64) {
        let (targets, snapshot) = {
            let mut state = self.lock();
            Self::push_journal_locked(&mut state, entry);
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
    }

    pub fn set_paused(&self, paused: bool, actor: &str, now_ms: i64) {
        let (targets, snapshot) = {
            let mut state = self.lock();
            state.paused = paused;
            if paused {
                state.active_until.clear();
            }
            Self::push_journal_locked(
                &mut state,
                JournalEntry {
                    event_id: Uuid::new_v4().simple().to_string(),
                    timestamp: now_ms,
                    actor: actor.to_string(),
                    effect_id: "system_pause".to_string(),
                    effect_label: if paused {
                        "Экстренная пауза".to_string()
                    } else {
                        "Система возобновлена".to_string()
                    },
                    status: "executed".to_string(),
                    detail: if paused {
                        "Все эффекты остановлены".to_string()
                    } else {
                        "Команды снова доступны".to_string()
                    },
                },
            );
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
    }

    /// Blocks or unblocks a connected guest by name and IP (`/64` for IPv6).
    /// `block_seconds`: `0` = unblock, `-1` = permanent, `1..=3600` = temporary.
    pub fn block_guest(
        &self,
        guest_id: &str,
        block_seconds: i32,
        actor: &str,
        now_ms: i64,
    ) -> Result<(), &'static str> {
        if block_seconds != -1 && !(0..=3600).contains(&block_seconds) {
            return Err("invalid_block_duration");
        }
        let (targets, snapshot) = {
            let mut state = self.lock();
            let Some(target) = state.guests.get(guest_id).cloned() else {
                return Err("user_not_found");
            };
            if target.is_admin {
                return Err("user_is_admin");
            }
            let name_key = target.name.to_lowercase();
            let detail = if block_seconds == 0 {
                state.blocked_names.remove(&name_key);
                if let Some(addr) = &target.address {
                    state.blocked_addresses.remove(addr);
                }
                state.block_records.retain(|rec| {
                    rec.name_key != name_key
                        && (target.address.is_none() || rec.address != target.address)
                });
                "Пользователь разблокирован".to_string()
            } else {
                let until = if block_seconds == -1 {
                    PERMANENT_BLOCK_UNTIL
                } else {
                    now_ms + i64::from(block_seconds) * 1000
                };
                state.blocked_names.insert(name_key.clone(), until);
                if let Some(addr) = &target.address {
                    state.blocked_addresses.insert(addr.clone(), until);
                }
                state.block_records.retain(|rec| {
                    rec.name_key != name_key
                        && (target.address.is_none() || rec.address != target.address)
                });
                state.block_records.push(BlockRecord {
                    id: Uuid::new_v4().simple().to_string(),
                    name: target.name.clone(),
                    name_key,
                    address: target.address.clone(),
                    until,
                });
                if block_seconds == -1 {
                    "Пользователь заблокирован до ручной разблокировки".to_string()
                } else {
                    format!("Пользователь заблокирован на {block_seconds} секунд")
                }
            };
            Self::push_journal_locked(
                &mut state,
                JournalEntry {
                    event_id: Uuid::new_v4().simple().to_string(),
                    timestamp: now_ms,
                    actor: actor.to_string(),
                    effect_id: "user_block".to_string(),
                    effect_label: format!("Блокировка: {}", target.name),
                    status: "executed".to_string(),
                    detail,
                },
            );
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
        Ok(())
    }

    /// Unblocks a stored block record by ID (works even after the guest disconnected).
    pub fn unblock_entry(&self, block_id: &str, actor: &str, now_ms: i64) -> bool {
        let (targets, snapshot) = {
            let mut state = self.lock();
            let Some(pos) = state.block_records.iter().position(|r| r.id == block_id) else {
                return false;
            };
            let removed = state.block_records.remove(pos);
            state.blocked_names.remove(&removed.name_key);
            if let Some(addr) = &removed.address {
                state.blocked_addresses.remove(addr);
            }
            Self::push_journal_locked(
                &mut state,
                JournalEntry {
                    event_id: Uuid::new_v4().simple().to_string(),
                    timestamp: now_ms,
                    actor: actor.to_string(),
                    effect_id: "user_block".to_string(),
                    effect_label: format!("Блокировка: {}", removed.name),
                    status: "executed".to_string(),
                    detail: "Пользователь разблокирован".to_string(),
                },
            );
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
        true
    }

    pub fn update_effect_config(&self, effect_id: EffectId, config: EffectConfig, now_ms: i64) {
        let (targets, snapshot) = {
            let mut state = self.lock();
            state.effects.insert(effect_id, config);
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
    }

    pub fn sync_all_effects(&self, effects: BTreeMap<EffectId, EffectConfig>, now_ms: i64) {
        let (targets, snapshot) = {
            let mut state = self.lock();
            state.effects = effects;
            let snapshot = Self::snapshots_locked(&state, now_ms);
            let targets = Self::targets_locked(&state);
            (targets, snapshot)
        };
        Self::broadcast(&targets, &snapshot);
    }

    /// Replaces the guest password and immediately disconnects every guest with WebSocket close
    /// code 1008 ("Password changed"). The host's phone stays.
    pub fn change_guest_password(&self, new_password: String) {
        let gone = {
            let mut state = self.lock();
            if new_password.len() < 4 || state.guest_password == new_password {
                return;
            }
            state.guest_password = new_password;
            Self::take_guests(&mut state, |guest| !guest.is_admin)
        };
        Self::close_all(&gone, 1008, "Password changed");
        self.refresh(now_unix_ms());
    }

    /// Disconnects all guests cleanly when the room stops.
    pub fn disconnect_all(&self, reason: &str) {
        let gone = {
            let mut state = self.lock();
            state.active_until.clear();
            Self::take_guests(&mut state, |_| true)
        };
        Self::close_all(&gone, 1001, reason);
    }

    pub fn update_local_room(&self, local_room: String) {
        self.lock().local_room = local_room.trim().to_ascii_uppercase();
    }

    pub fn clear_journal(&self) {
        self.lock().journal.clear();
    }

    pub fn ws_snapshot(&self, now_ms: i64) -> WsSnapshot {
        let state = self.lock();
        Self::build_ws_snapshot_locked(&state, now_ms, None)
    }

    pub fn guests_view(&self, now_ms: i64) -> Vec<GuestInfo> {
        let state = self.lock();
        let mut list: Vec<GuestInfo> = state
            .guests
            .values()
            .map(|guest| {
                let stored = Self::blocked_until_locked(&state, guest);
                let blocked_permanently = stored == PERMANENT_BLOCK_UNTIL;
                let blocked_until = if blocked_permanently || stored > now_ms {
                    stored
                } else {
                    0
                };
                GuestInfo {
                    id: guest.id.clone(),
                    name: guest.name.clone(),
                    joined_at: guest.joined_at,
                    last_action_at: guest.last_action_at,
                    last_action_effect_id: guest.last_action_effect_id,
                    blocked_until,
                    blocked_permanently,
                    is_admin: guest.is_admin,
                }
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        list
    }

    pub fn active_blocks_view(&self, now_ms: i64) -> Vec<BlockEntry> {
        let mut state = self.lock();
        state
            .block_records
            .retain(|rec| rec.until == PERMANENT_BLOCK_UNTIL || rec.until > now_ms);
        Self::blocks_locked(&state, now_ms)
    }

    fn blocks_locked(state: &InnerState, now_ms: i64) -> Vec<BlockEntry> {
        state
            .block_records
            .iter()
            .filter(|rec| rec.until == PERMANENT_BLOCK_UNTIL || rec.until > now_ms)
            .map(|rec| BlockEntry {
                id: rec.id.clone(),
                name: rec.name.clone(),
                has_address_block: rec.address.is_some(),
                blocked_until: rec.until,
                blocked_permanently: rec.until == PERMANENT_BLOCK_UNTIL,
            })
            .collect()
    }

    pub fn effects_view(&self, now_ms: i64) -> Vec<EffectView> {
        Self::effects_locked(&self.lock(), now_ms)
    }

    fn effects_locked(state: &InnerState, now_ms: i64) -> Vec<EffectView> {
        all_effect_definitions()
            .into_iter()
            .map(|def| {
                let cfg = state.effects.get(&def.id).cloned().unwrap_or(EffectConfig {
                    enabled: true,
                    cooldown_seconds: def.default_cooldown_seconds,
                    duration_seconds: def.default_duration_seconds,
                });
                let next_available_at = state.cooldowns.get(&def.id).copied().unwrap_or(0);
                let active = state.active_until.get(&def.id).copied().unwrap_or(0);
                EffectView {
                    id: def.id,
                    default_label: def.default_label,
                    category: def.category,
                    icon: def.icon,
                    enabled: cfg.enabled,
                    cooldown_seconds: cfg.cooldown_seconds,
                    duration_seconds: cfg.duration_seconds,
                    supports_duration: def.supports_duration,
                    min_duration_seconds: def.min_duration_seconds,
                    max_duration_seconds: def.max_duration_seconds,
                    next_available_at: if next_available_at > now_ms {
                        next_available_at
                    } else {
                        0
                    },
                    active_until: if active > now_ms { active } else { 0 },
                }
            })
            .collect()
    }

    pub fn journal_view(&self) -> Vec<JournalEntry> {
        let state = self.lock();
        state.journal.iter().rev().cloned().collect()
    }

    fn blocked_until_locked(state: &InnerState, guest: &ConnectedGuest) -> i64 {
        // A friend in the same home has the same address.
        if guest.is_admin {
            return 0;
        }
        let by_name = state
            .blocked_names
            .get(&guest.name.to_lowercase())
            .copied()
            .unwrap_or(0);
        let by_addr = guest
            .address
            .as_ref()
            .and_then(|addr| state.blocked_addresses.get(addr).copied())
            .unwrap_or(0);
        by_name.max(by_addr)
    }

    fn push_journal_locked(state: &mut InnerState, entry: JournalEntry) {
        state.journal.push_back(entry);
        while state.journal.len() > MAX_JOURNAL_ENTRIES {
            state.journal.pop_front();
        }
    }

    fn targets_locked(state: &InnerState) -> Vec<Target> {
        state
            .guests
            .values()
            .map(|guest| (guest.tx.clone(), guest.is_admin))
            .collect()
    }

    fn snapshots_locked(state: &InnerState, now_ms: i64) -> Snapshots {
        let host = state.guests.values().any(|guest| guest.is_admin).then(|| {
            let admin = WsAdmin {
                effects: Self::effects_locked(state, now_ms),
                blocks: Self::blocks_locked(state, now_ms),
                invitation_url: state.invitation_url.clone(),
                warning: state.warning,
            };
            Self::build_ws_snapshot_locked(state, now_ms, Some(admin))
        });
        Snapshots {
            guests: Self::build_ws_snapshot_locked(state, now_ms, None),
            host,
        }
    }

    fn broadcast(targets: &[Target], snapshots: &Snapshots) {
        let pick = |admin: bool| -> Vec<_> {
            targets
                .iter()
                .filter(|(_, is_admin)| *is_admin == admin)
                .map(|(tx, _)| tx.clone())
                .collect()
        };
        Self::broadcast_json(&pick(false), &snapshots.guests);
        if let Some(host) = &snapshots.host {
            Self::broadcast_json(&pick(true), host);
        }
    }

    fn build_ws_snapshot_locked(
        state: &InnerState,
        now_ms: i64,
        admin: Option<WsAdmin>,
    ) -> WsSnapshot {
        let mut controllers: Vec<WsController> = state
            .guests
            .values()
            .map(|guest| {
                let stored = Self::blocked_until_locked(state, guest);
                let blocked_permanently = stored == PERMANENT_BLOCK_UNTIL;
                let blocked_until = if blocked_permanently || stored > now_ms {
                    stored
                } else {
                    0
                };
                WsController {
                    id: guest.id.clone(),
                    name: guest.name.clone(),
                    role: if guest.is_admin {
                        "admin"
                    } else {
                        "controller"
                    },
                    blocked_until,
                    blocked_permanently,
                }
            })
            .collect();
        controllers.sort_by(|a, b| a.name.cmp(&b.name));

        let effects: Vec<WsEffect> = all_effect_definitions()
            .into_iter()
            .filter_map(|def| {
                let cfg = state.effects.get(&def.id).cloned().unwrap_or(EffectConfig {
                    enabled: true,
                    cooldown_seconds: def.default_cooldown_seconds,
                    duration_seconds: def.default_duration_seconds,
                });
                if !cfg.enabled {
                    return None;
                }
                let next_available_at = state.cooldowns.get(&def.id).copied().unwrap_or(0);
                let active = state.active_until.get(&def.id).copied().unwrap_or(0);
                Some(WsEffect {
                    id: def.id,
                    label: def.default_label,
                    category: def.category,
                    icon: def.icon,
                    cooldown_seconds: cfg.cooldown_seconds,
                    duration_seconds: cfg.duration_seconds,
                    next_available_at,
                    active_until: if active > now_ms { active } else { 0 },
                })
            })
            .collect();

        let events: Vec<JournalEntry> = state
            .journal
            .iter()
            .rev()
            .take(MAX_SNAPSHOT_EVENTS)
            .cloned()
            .collect();

        WsSnapshot {
            kind: "snapshot",
            room_code: state.local_room.clone(),
            paused: state.paused,
            agent_connected: true,
            controllers,
            server_time: now_ms,
            effects,
            events,
            admin,
        }
    }

    fn broadcast_json<T: Serialize>(targets: &[mpsc::Sender<OutboundWsMessage>], payload: &T) {
        if targets.is_empty() {
            return;
        }
        let Ok(json) = serde_json::to_string(payload) else {
            return;
        };
        let text: Arc<str> = Arc::from(json);
        for tx in targets {
            let _ = tx.try_send(OutboundWsMessage::Text(Arc::clone(&text)));
        }
    }
}

pub fn now_unix_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
