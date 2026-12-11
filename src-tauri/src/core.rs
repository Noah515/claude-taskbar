//! One thread owns the State: applies inputs, requests a tick every 5 s, emits coalesced snapshots.
//! Anything slow (file/process probes, toasts, sounds) runs on its own thread and talks back by channel.
use crate::{facts, model::*, reducer};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc::{channel, RecvTimeoutError, Sender}, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct CoreHandle {
    pub tx: Sender<Input>,
    /// session_id -> window, kept current after every change (focus_session reads it)
    pub windows: Arc<Mutex<HashMap<String, WindowRef>>>,
    /// true while any session is working or waiting; the usage poller polls faster then
    pub activity: Arc<AtomicBool>,
}

pub fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64 }

const TICK: Duration = Duration::from_secs(5);
const MIN_GAP: Duration = Duration::from_millis(50);

pub fn spawn(sink: Box<dyn Fn(Snapshot) + Send>, on_notify: Box<dyn Fn(Notify) + Send>, env: Arc<Mutex<SnapshotEnv>>) -> CoreHandle {
    let (tx, rx) = channel::<Input>();
    let windows = Arc::new(Mutex::new(HashMap::new()));
    let activity = Arc::new(AtomicBool::new(false));
    let (win, act) = (windows.clone(), activity.clone());

    // notifications: toast + chime can block, so they never run on the state thread
    let (ntx, nrx) = channel::<Notify>();
    std::thread::spawn(move || for n in nrx { on_notify(n); });

    // facts: process/file probes, answered as an ordinary Tick input
    let (ftx, frx) = channel::<Vec<facts::Probe>>();
    let tick_tx = tx.clone();
    std::thread::spawn(move || {
        for probes in frx { if tick_tx.send(Input::Tick(facts::gather(&probes))).is_err() { break; } }
    });

    std::thread::spawn(move || {
        let mut st = State { saved: crate::winstore::load(), ..State::default() };
        let mut saved_on_disk = crate::winstore::entries(&st);
        let mut seq = 0u64;
        let mut tick_due = Instant::now() + TICK;
        let mut last_emit: Option<Instant> = None;
        let mut changed = false;
        loop {
            let mut batch = vec![];
            // wake for the next hidden-permission deadline as well as the 5 s tick
            let wake = reducer::next_deadline(&st).map(|d| Instant::now() + Duration::from_millis(d.saturating_sub(now_ms()) + 5));
            let until = wake.map_or(tick_due, |w| w.min(tick_due));
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(i) => batch.push(i),
                Err(RecvTimeoutError::Timeout) => batch.push(Input::Refresh), // reduce() promotes anything now due
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if let Some(t) = last_emit { if let Some(rest) = MIN_GAP.checked_sub(t.elapsed()) { std::thread::sleep(rest); } }
            while let Ok(i) = rx.try_recv() { batch.push(i); }
            for i in batch {
                for fx in reducer::reduce(&mut st, i, now_ms()) {
                    match fx { Effect::Changed => changed = true, Effect::Notify(n) => { let _ = ntx.send(n); } }
                }
            }
            let now_saved = crate::winstore::entries(&st);
            if now_saved != saved_on_disk {
                let alive: Vec<_> = now_saved.iter().filter(|w| crate::winstore::still_valid(w)).cloned().collect();
                crate::winstore::save(&alive);
                saved_on_disk = now_saved;
            }
            // checked after the batch, so a continuous event stream cannot starve the tick
            if Instant::now() >= tick_due {
                tick_due = Instant::now() + TICK;
                let _ = ftx.send(facts::probes(&st));
            }
            if changed {
                changed = false;
                seq += 1;
                *win.lock().unwrap() = st.sessions.iter().filter_map(|s| s.window.map(|w| (s.id.clone(), w))).collect();
                act.store(st.sessions.iter().any(|s| !matches!(s.own, AgentState::Asleep | AgentState::Stale | AgentState::Done)), Ordering::Relaxed);
                let e = env.lock().unwrap().clone();
                let mut snap = reducer::snapshot(&st, now_ms(), &e);
                snap.seq = seq;
                sink(snap);
                last_emit = Some(Instant::now());
            }
        }
    });
    let _ = tx.send(Input::Refresh); // first snapshot
    CoreHandle { tx, windows, activity }
}
