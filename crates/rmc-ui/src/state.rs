//! Oberflächenzustand ohne GPUI, damit er sich ohne Fenster testen lässt.

use std::collections::HashMap;

use rmc_core::{ListDiff, TimelineItem, TimelineKind};

/// Höchstzahl gleichzeitig gehaltener Timelines.
pub const OPEN_ROOM_LIMIT: usize = 3;
/// Nachrichten desselben Absenders innerhalb dieser Spanne werden gruppiert.
const GROUP_WINDOW_MS: u64 = 5 * 60 * 1000;
/// Versuche je Länge; ein Abruf kann nur ausgeblendete Ereignisse liefern.
const MAX_REQUESTS_WITHOUT_PROGRESS: u8 = 3;

/// Was die virtuelle Liste nach einer Änderung tun muss.
#[derive(Debug, PartialEq, Eq)]
pub enum ListOp {
    Reset {
        count: usize,
    },
    Splice {
        start: usize,
        removed: usize,
        added: usize,
    },
    /// Gleiche Anzahl Zeilen, aber eine Höhe kann sich geändert haben.
    Remeasure {
        start: usize,
        end: usize,
    },
}

#[derive(Default)]
pub struct Timeline {
    pub items: Vec<TimelineItem>,
    pub loading: bool,
    pub reached_start: bool,
    /// Auch Nachrichten anderer dürfen gelöscht werden.
    pub delete_others: bool,
    /// Länge und Anzahl der Anfragen ohne Fortschritt, verhindert Endlosschleifen.
    requested_at: (usize, u8),
}

impl Timeline {
    pub fn apply(&mut self, diff: ListDiff<TimelineItem>) -> Vec<ListOp> {
        let len = self.items.len();
        let splice = |start, removed, added| ListOp::Splice {
            start,
            removed,
            added,
        };
        let op = match &diff {
            ListDiff::Append { values } => splice(len, 0, values.len()),
            ListDiff::Clear => ListOp::Reset { count: 0 },
            ListDiff::PushFront { .. } => splice(0, 0, 1),
            ListDiff::PushBack { .. } => splice(len, 0, 1),
            ListDiff::PopFront if len > 0 => splice(0, 1, 0),
            ListDiff::PopBack if len > 0 => splice(len - 1, 1, 0),
            ListDiff::Insert { index, .. } => splice((*index).min(len), 0, 1),
            ListDiff::Set { index, .. } if *index < len => ListOp::Remeasure {
                start: *index,
                end: index + 1,
            },
            ListDiff::Remove { index } if *index < len => splice(*index, 1, 0),
            ListDiff::Truncate { length } if *length < len => splice(*length, len - length, 0),
            ListDiff::Reset { values } => ListOp::Reset {
                count: values.len(),
            },
            _ => return Vec::new(),
        };
        diff.apply(&mut self.items);

        // Die Gruppierung hängt vom Vorgänger ab: die Zeile danach neu messen.
        let next = match op {
            ListOp::Splice { start, added, .. } => Some(start + added),
            ListOp::Remeasure { end, .. } => Some(end),
            ListOp::Reset { .. } => None,
        };
        let mut ops = vec![op];
        if let Some(next) = next.filter(|&next| next < self.items.len()) {
            ops.push(ListOp::Remeasure {
                start: next,
                end: next + 1,
            });
        }
        ops
    }

    /// Ob die Zeile ohne Absenderkopf direkt an die vorige anschließt.
    pub fn is_continuation(&self, index: usize) -> bool {
        let message = |i: usize| match self.items.get(i).map(|item| &item.kind) {
            Some(TimelineKind::Message(message)) => Some(message),
            _ => None,
        };
        let (Some(previous), Some(current)) =
            (index.checked_sub(1).and_then(message), message(index))
        else {
            return false;
        };
        previous.sender_id == current.sender_id
            && current.reply_to.is_none()
            && current.timestamp_ms.saturating_sub(previous.timestamp_ms) < GROUP_WINDOW_MS
    }

    /// Schlüssel der Nachricht, die gerade unten dazukam. Beim ersten Laden
    /// und bei ganzen Stapeln gibt es keine.
    pub fn pushed_message(&self, before: usize, ops: &[ListOp]) -> Option<&str> {
        let pushed = matches!(ops, [ListOp::Splice { start, removed: 0, added: 1 }]
            if *start == before && before > 0);
        self.items
            .last()
            .filter(|item| pushed && matches!(item.kind, TimelineKind::Message(_)))
            .map(|item| item.key.as_str())
    }

    /// Liefert `true`, wenn jetzt ältere Nachrichten angefragt werden sollen.
    pub fn request_older(&mut self) -> bool {
        let len = self.items.len();
        let (requested_len, attempts) = self.requested_at;
        let attempts = if requested_len == len { attempts } else { 0 };
        if self.loading || self.reached_start || attempts >= MAX_REQUESTS_WITHOUT_PROGRESS {
            return false;
        }
        self.requested_at = (len, attempts + 1);
        // Bis die Antwort eintrifft, keine zweite Anfrage.
        self.loading = true;
        true
    }
}

/// Die zuletzt genutzten Timelines, der offene Raum zuletzt.
#[derive(Default)]
pub struct OpenRooms {
    pub timelines: HashMap<String, Timeline>,
    order: Vec<String>,
}

impl OpenRooms {
    pub fn active(&self) -> Option<&str> {
        self.order.last().map(String::as_str)
    }

    pub fn active_timeline(&self) -> Option<&Timeline> {
        self.timelines.get(self.active()?)
    }

    pub fn active_timeline_mut(&mut self) -> Option<&mut Timeline> {
        let id = self.order.last()?;
        self.timelines.get_mut(id)
    }

    /// Macht `room_id` aktiv. Gibt zurück, ob der Raum neu geöffnet werden muss
    /// und welcher Raum dafür geschlossen wird.
    pub fn open(&mut self, room_id: &str) -> (bool, Option<String>) {
        let is_new = !self.timelines.contains_key(room_id);
        self.order.retain(|id| id != room_id);
        self.order.push(room_id.to_owned());
        self.timelines.entry(room_id.to_owned()).or_default();
        let evicted = (self.order.len() > OPEN_ROOM_LIMIT).then(|| self.order.remove(0));
        if let Some(id) = &evicted {
            self.timelines.remove(id);
        }
        (is_new, evicted)
    }

    /// Verwirft die Timeline eines Raums.
    pub fn close(&mut self, room_id: &str) {
        self.order.retain(|id| id != room_id);
        self.timelines.remove(room_id);
    }

    pub fn clear(&mut self) {
        self.timelines.clear();
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmc_core::{Message, SendState};

    fn message(key: &str, sender: &str, timestamp_ms: u64) -> TimelineItem {
        TimelineItem {
            key: key.into(),
            kind: TimelineKind::Message(Message {
                sender_id: sender.into(),
                sender_name: sender.into(),
                sender_avatar: None,
                body: "x".into(),
                formatted: None,
                mentioned: false,
                mention_names: Default::default(),
                timestamp_ms,
                is_own: false,
                edited: false,
                emote: false,
                editable: false,
                send_state: SendState::Sent,
                reactions: Vec::new(),
                reply_to: None,
                attachment: None,
            }),
        }
    }

    #[test]
    fn prepend_splices_at_start_and_remeasures_follower() {
        let mut timeline = Timeline::default();
        timeline.apply(ListDiff::PushBack {
            value: message("b", "a", 2),
        });
        let ops = timeline.apply(ListDiff::PushFront {
            value: message("a", "a", 1),
        });
        assert_eq!(
            ops,
            [
                ListOp::Splice {
                    start: 0,
                    removed: 0,
                    added: 1
                },
                ListOp::Remeasure { start: 1, end: 2 },
            ]
        );
        assert!(timeline.is_continuation(1));
        assert!(!timeline.is_continuation(0));
    }

    #[test]
    fn only_single_new_messages_are_fresh() {
        let mut timeline = Timeline::default();
        let mut push = |key: &str| {
            let before = timeline.items.len();
            let ops = timeline.apply(ListDiff::PushBack {
                value: message(key, "a", 1),
            });
            timeline.pushed_message(before, &ops).map(str::to_owned)
        };
        assert_eq!(push("a"), None, "erstes Laden");
        assert_eq!(push("b").as_deref(), Some("b"));
        let before = timeline.items.len();
        let ops = timeline.apply(ListDiff::PushFront {
            value: message("alt", "a", 0),
        });
        assert_eq!(timeline.pushed_message(before, &ops), None);
    }

    #[test]
    fn out_of_range_diffs_are_ignored() {
        let mut timeline = Timeline::default();
        assert!(timeline.apply(ListDiff::PopBack).is_empty());
        assert!(timeline.apply(ListDiff::Remove { index: 3 }).is_empty());
    }

    #[test]
    fn older_messages_are_not_requested_forever_without_progress() {
        let mut timeline = Timeline::default();
        for _ in 0..MAX_REQUESTS_WITHOUT_PROGRESS {
            assert!(timeline.request_older());
            assert!(!timeline.request_older(), "läuft noch");
            timeline.loading = false;
        }
        assert!(!timeline.request_older());
        timeline.apply(ListDiff::PushBack {
            value: message("a", "a", 1),
        });
        assert!(timeline.request_older());
    }

    #[test]
    fn least_recently_used_room_is_evicted() {
        let mut rooms = OpenRooms::default();
        for id in ["a", "b", "c"] {
            assert_eq!(rooms.open(id), (true, None));
        }
        assert_eq!(rooms.open("a"), (false, None));
        assert_eq!(rooms.open("d"), (true, Some("b".into())));
        assert_eq!(rooms.active(), Some("d"));
    }
}
