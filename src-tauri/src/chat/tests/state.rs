use super::*;
use crate::chat::limits::*;
use crate::chat::state::ChatState;
use crate::chat::QuestionInput;

/// Due byte per carattere.
const E_GRAVE: char = '\u{e8}';
/// Tre byte per carattere: 64 KiB non e' un suo multiplo.
const EURO: char = '\u{20ac}';
const EURO_BYTES: usize = 3;

fn tool_with(diffs: Vec<FileDiff>) -> ChatItem {
    ChatItem::Tool {
        id: "t".to_string(),
        name: "edit".to_string(),
        title: None,
        input: "in".to_string(),
        status: ToolStatus::Done,
        output: None,
        diffs,
        truncated: false,
    }
}

fn diff(patch: &str) -> FileDiff {
    FileDiff { path: "a.rs".to_string(), patch: patch.to_string(), truncated: false }
}

fn snapshot_items(state: &ChatState) -> Vec<ChatItem> {
    match state.snapshot() {
        ChatEvent::Snapshot { items } => items,
        other => panic!("atteso Snapshot, ottenuto {other:?}"),
    }
}

fn ids(state: &ChatState) -> Vec<String> {
    snapshot_items(state).iter().map(|i| i.id().to_string()).collect()
}

fn state_with(items: Vec<ChatItem>) -> ChatState {
    let mut state = ChatState::default();
    state.apply(ChatEvent::Snapshot { items });
    state
}

fn only_item(state: &ChatState) -> ChatItem {
    let mut items = snapshot_items(state);
    assert_eq!(items.len(), 1);
    items.remove(0)
}

#[test]
fn snapshot_drops_invalid_ids_and_dedupes_keeping_the_first_position_and_the_last_value() {
    let long = "x".repeat(MAX_ID_BYTES + 1);
    let mut state = ChatState::default();
    let out = state.apply(ChatEvent::Snapshot {
        items: vec![notice("a"), notice(""), assistant("b", "uno"), notice(&long), assistant("b", "due"), notice("c")],
    });
    assert_eq!(ids(&state), ["a", "b", "c"]);
    assert_eq!(snapshot_items(&state)[1], assistant("b", "due"));
    assert_eq!(out, vec![state.snapshot()]);
}

#[test]
fn snapshot_keeps_only_the_newest_items() {
    let items = (0..MAX_ITEMS + 3).map(|n| notice(&n.to_string())).collect();
    let mut state = state_with(items);
    let kept = ids(&state);
    assert_eq!(kept.len(), MAX_ITEMS);
    assert_eq!(kept[0], "3");
    assert_eq!(kept[MAX_ITEMS - 1], (MAX_ITEMS + 2).to_string());
    // L'indice resta coerente dopo lo scarto.
    assert_eq!(state.apply(remove("3")), vec![remove("3")]);
}

#[test]
fn upsert_appends_new_items_replaces_in_place_and_is_idempotent() {
    let mut state = state_with(vec![notice("a"), assistant("b", "x")]);
    assert_eq!(state.apply(upsert(notice("c"))), vec![upsert(notice("c"))]);
    assert_eq!(state.apply(upsert(assistant("b", "xy"))), vec![upsert(assistant("b", "xy"))]);
    assert_eq!(ids(&state), ["a", "b", "c"]);
    assert_eq!(snapshot_items(&state)[1], assistant("b", "xy"));
    assert!(state.apply(upsert(assistant("b", "xy"))).is_empty());
}

#[test]
fn upsert_with_an_invalid_id_is_ignored() {
    let mut state = ChatState::default();
    assert!(state.apply(upsert(notice(""))).is_empty());
    assert!(ids(&state).is_empty());
}

#[test]
fn upsert_over_the_item_limit_removes_the_oldest() {
    let mut state = state_with((0..MAX_ITEMS).map(|n| notice(&n.to_string())).collect());
    let out = state.apply(upsert(notice("nuovo")));
    assert_eq!(out, vec![upsert(notice("nuovo")), remove("0")]);
    let kept = ids(&state);
    assert_eq!(kept.len(), MAX_ITEMS);
    assert_eq!(kept[0], "1");
    assert_eq!(kept[MAX_ITEMS - 1], "nuovo");
}

#[test]
fn append_text_extends_assistant_and_reasoning() {
    let reasoning =
        ChatItem::Reasoning { id: "r".to_string(), text: "a".to_string(), streaming: true, truncated: false };
    let mut state = state_with(vec![assistant("m", "ciao"), reasoning]);
    assert_eq!(state.apply(append("m", " mondo")), vec![append("m", " mondo")]);
    assert_eq!(state.apply(append("r", "b")), vec![append("r", "b")]);
    let items = snapshot_items(&state);
    assert_eq!(items[0], assistant("m", "ciao mondo"));
    assert!(matches!(&items[1], ChatItem::Reasoning { text, .. } if text == "ab"));
}

#[test]
fn append_text_to_an_unknown_id_or_another_kind_is_ignored() {
    let mut state = state_with(vec![notice("n")]);
    assert!(state.apply(append("nessuno", "x")).is_empty());
    assert!(state.apply(append("n", "x")).is_empty());
    assert_eq!(snapshot_items(&state), vec![notice("n")]);
}

#[test]
fn append_past_the_text_limit_becomes_an_upsert_flagged_truncated_then_drops_deltas() {
    let mut state = state_with(vec![assistant("m", &"a".repeat(MAX_TEXT_BYTES - 1))]);
    // Resta un byte di spazio: il carattere da due byte non entra, il taglio e' su un confine.
    let out = state.apply(append("m", &format!("{E_GRAVE}b")));
    assert_eq!(out.len(), 1);
    let ChatEvent::Upsert { item } = &out[0] else { panic!("atteso Upsert, ottenuto {out:?}") };
    let ChatItem::Assistant { text, truncated, .. } = item else { panic!("atteso Assistant") };
    assert!(*truncated);
    assert_eq!(text.len(), MAX_TEXT_BYTES - 1);
    assert!(state.apply(append("m", "ancora")).is_empty());
    assert_eq!(only_item(&state), *item);
}

#[test]
fn normalization_cuts_texts_on_a_char_boundary_and_sets_truncated() {
    let item = ChatItem::User {
        id: "u".to_string(),
        text: E_GRAVE.to_string().repeat(MAX_TEXT_BYTES),
        origin: ChatOrigin::Chat,
        truncated: false,
    };
    let mut state = ChatState::default();
    state.apply(upsert(item));
    let ChatItem::User { text, truncated, .. } = only_item(&state) else { panic!("atteso User") };
    assert!(truncated);
    assert_eq!(text.len(), MAX_TEXT_BYTES);
    assert!(text.chars().all(|c| c == E_GRAVE));
}

#[test]
fn normalization_never_splits_a_multibyte_character() {
    let long = EURO.to_string().repeat(MAX_TEXT_BYTES);
    let item = ChatItem::Notice { id: "n".to_string(), level: NoticeLevel::Warn, text: long };
    let mut state = ChatState::default();
    state.apply(upsert(item));
    let ChatItem::Notice { text, .. } = only_item(&state) else { panic!("atteso Notice") };
    assert!(text.len() <= MAX_TEXT_BYTES && MAX_TEXT_BYTES - text.len() < EURO_BYTES);
    assert!(text.chars().all(|c| c == EURO));
}

#[test]
fn tool_diffs_are_capped_in_size_and_number() {
    let mut diffs: Vec<_> = (0..MAX_DIFFS_PER_TOOL + 2).map(|_| diff("+riga")).collect();
    diffs[0] = diff(&EURO.to_string().repeat(MAX_DIFF_BYTES));
    let mut state = ChatState::default();
    state.apply(upsert(tool_with(diffs)));
    let ChatItem::Tool { diffs, truncated, .. } = only_item(&state) else { panic!("atteso Tool") };
    assert_eq!(diffs.len(), MAX_DIFFS_PER_TOOL);
    assert!(truncated, "i diff scartati segnano lo strumento");
    assert!(diffs[0].truncated);
    assert!(diffs[0].patch.len() <= MAX_DIFF_BYTES && MAX_DIFF_BYTES - diffs[0].patch.len() < EURO_BYTES);
    assert!(!diffs[1].truncated);
}

#[test]
fn tool_input_and_output_are_cut_and_flag_the_tool() {
    let item = ChatItem::Tool {
        id: "t".to_string(),
        name: "bash".to_string(),
        title: Some("t".to_string()),
        input: "i".repeat(MAX_TEXT_BYTES + 1),
        status: ToolStatus::Done,
        output: Some("o".repeat(MAX_TEXT_BYTES + 5)),
        diffs: Vec::new(),
        truncated: false,
    };
    let state = state_with(vec![item]);
    let ChatItem::Tool { input, output, truncated, .. } = only_item(&state) else { panic!("atteso Tool") };
    assert!(truncated);
    assert_eq!(input.len(), MAX_TEXT_BYTES);
    assert_eq!(output.map(|o| o.len()), Some(MAX_TEXT_BYTES));
}

#[test]
fn lists_are_capped() {
    let todo = ChatItem::Todo {
        id: "td".to_string(),
        items: (0..MAX_TODO_ITEMS + 4)
            .map(|n| TodoEntry { text: n.to_string(), status: TodoStatus::Pending })
            .collect(),
    };
    let choices = (0..MAX_CHOICES + 1).map(|n| n.to_string()).collect();
    let question = ChatItem::terminal_question("q".to_string(), "p".to_string(), choices);
    let perm = ChatItem::Permission {
        id: "p".to_string(),
        tool: "t".to_string(),
        summary: "s".to_string(),
        resources: (0..MAX_RESOURCES + 1).map(|n| n.to_string()).collect(),
        options: vec![PermissionDecision::Once],
        state: PermissionState::Open,
    };
    let items = snapshot_items(&state_with(vec![todo, question, perm]));
    assert!(matches!(&items[0], ChatItem::Todo { items, .. } if items.len() == MAX_TODO_ITEMS));
    let ChatItem::Question { request, .. } = &items[1] else { panic!("manca la domanda") };
    assert!(matches!(&request.fields[0].input, QuestionInput::Choice { options, .. } if options.len() == MAX_CHOICES));
    assert!(matches!(&items[2], ChatItem::Permission { resources, .. } if resources.len() == MAX_RESOURCES));
}

#[test]
fn remove_is_forwarded_only_when_the_item_existed() {
    let mut state = state_with(vec![notice("a"), assistant("b", "x")]);
    assert_eq!(state.apply(remove("a")), vec![remove("a")]);
    assert!(state.apply(remove("a")).is_empty());
    assert_eq!(ids(&state), ["b"]);
    // Dopo la rimozione l'indice punta ancora all'elemento giusto.
    assert_eq!(state.apply(append("b", "y")), vec![append("b", "y")]);
}

#[test]
fn closed_sets_the_flag_and_is_forwarded() {
    let mut state = ChatState::default();
    assert!(!state.is_closed());
    let event = ChatEvent::Closed { reason: Some("fine".to_string()) };
    assert_eq!(state.apply(event.clone()), vec![event]);
    assert!(state.is_closed());
}

#[test]
fn open_permission_offers_the_options_only_while_open() {
    use PermissionDecision::{Once, Reject};
    let state = state_with(vec![
        permission("p1", &[Once, Reject], PermissionState::Open),
        permission("p2", &[Once], PermissionState::Answered { decision: Once }),
        permission("p3", &[Once], PermissionState::Expired),
        notice("n"),
    ]);
    assert_eq!(state.open_permission("p1"), Some(&[Once, Reject][..]));
    assert!(state.open_permission("p2").is_none());
    assert!(state.open_permission("p3").is_none());
    assert!(state.open_permission("n").is_none());
    assert!(state.open_permission("nessuno").is_none());
}
