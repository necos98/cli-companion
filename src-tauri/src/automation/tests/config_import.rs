//! Cambio di tutta la configurazione: solo a code ferme, e senza farne partire una.

use super::*;

/// Le fasce orarie non sono aperte: cio' che si accoda aspetta.
fn closed() -> (AutomationState, FakeHost) {
    let (st, h) = (AutomationState::default(), FakeHost::with_delivery(DeliveryMode::Commit, false));
    *h.use_schedule.lock().unwrap() = true;
    st.schedule_set(&h, Schedule { enabled: true, ..Schedule::default() }, now_millis()).unwrap();
    (st, h)
}

type Change = Result<((), Option<Schedule>), String>;

#[test]
fn a_running_task_refuses_the_change_before_anything_is_written() {
    let (st, h) = (AutomationState::default(), FakeHost::with_delivery(DeliveryMode::Commit, false));
    queue(&st, &h, vec![spec("a", &[])]);
    let refused = st.change_configuration(&h, |_| -> Change { panic!("applicato") });
    assert!(refused.unwrap_err().contains("task in corso"));
    finish(&st, &h, &session_of(&st, &h, "a"), "completed");
    assert!(st.change_configuration(&h, |_| -> Change { Ok(((), None)) }).is_ok());
}

#[test]
fn ready_tasks_wait_for_the_user_after_the_change() {
    let (st, h) = closed();
    queue(&st, &h, vec![spec("a", &[])]);
    assert!(h.spawns().is_empty(), "fuori dalle fasce orarie");
    // Con le fasce nuove partirebbe subito.
    let (_, paused) = st.change_configuration(&h, |_| -> Change { Ok(((), Some(Schedule::default()))) }).unwrap();
    assert_eq!(paused, ["ws-1"]);
    assert!(h.spawns().is_empty() && view(&st, &h).paused);
}

#[test]
fn a_failed_change_leaves_schedule_and_queues_alone() {
    let (st, h) = closed();
    queue(&st, &h, vec![spec("a", &[])]);
    assert!(st.change_configuration(&h, |_| -> Change { Err("no".into()) }).is_err());
    assert!(!view(&st, &h).paused);
    let unchanged = |schedule: &Schedule| -> Change {
        assert!(schedule.enabled);
        Ok(((), None))
    };
    st.change_configuration(&h, unchanged).unwrap();
}
