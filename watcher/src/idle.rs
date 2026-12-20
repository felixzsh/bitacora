use crate::aw::{AwBucket, AwClient};
use chrono::Utc;
use serde_json::{Map, Value};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{
    delegate_noop, Connection, Dispatch, QueueHandle,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    Event as IdleEvent, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

fn afk_data(afk: bool) -> Map<String, Value> {
    let mut data = Map::new();
    data.insert(
        "status".into(),
        Value::String(if afk { "afk" } else { "not-afk" }.into()),
    );
    data
}

struct State {
    idle: bool,
    _seat: wl_seat::WlSeat,
    _notification: ExtIdleNotificationV1,
    _notifier: ExtIdleNotifierV1,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore wl_seat::WlSeat);
delegate_noop!(State: ignore ExtIdleNotifierV1);

impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: IdleEvent,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            IdleEvent::Idled => state.idle = true,
            IdleEvent::Resumed => state.idle = false,
            _ => {}
        }
    }
}

fn run_inner(
    aw: &AwClient,
    bucket_id: &str,
    hostname: &str,
    timeout_secs: u64,
    heartbeat_secs: f64,
    stop: &AtomicBool,
) -> Result<(), String> {
    let conn = Connection::connect_to_env()
        .map_err(|e| format!("cannot connect to Wayland: {e}"))?;
    let (globals, mut queue) =
        registry_queue_init::<State>(&conn).map_err(|e| format!("Wayland registry: {e}"))?;
    let qh = queue.handle();
    let notifier: ExtIdleNotifierV1 = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "compositor lacks ext-idle-notify-v1".to_string())?;
    let seat: wl_seat::WlSeat = globals
        .bind(&qh, 1..=1, ())
        .map_err(|_| "compositor has no seat".to_string())?;
    let timeout_ms = (timeout_secs.saturating_mul(1000)).min(u32::MAX as u64) as u32;
    let notification: ExtIdleNotificationV1 =
        notifier.get_idle_notification(timeout_ms, &seat, &qh, ());

    let mut state = State {
        idle: false,
        _seat: seat,
        _notification: notification,
        _notifier: notifier,
    };
    queue
        .roundtrip(&mut state)
        .map_err(|e| format!("Wayland roundtrip: {e}"))?;

    let mut bucket = AwBucket::new(
        bucket_id.to_string(),
        "afkstatus",
        "aw-watcher-afk",
        hostname.to_string(),
        heartbeat_secs,
    );
    bucket.update(aw, Some(afk_data(state.idle)), Utc::now());

    while !stop.load(Ordering::Relaxed) {
        let _ = queue.flush();
        if let Some(guard) = queue.prepare_read() {
            let fd = guard.connection_fd().as_raw_fd();
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, 500) };
            if rc > 0 {
                let _ = guard.read();
            }
        }
        if let Err(e) = queue.dispatch_pending(&mut state) {
            return Err(format!("Wayland dispatch: {e}"));
        }
        bucket.update(aw, Some(afk_data(state.idle)), Utc::now());
    }
    bucket.close(aw, Utc::now());
    Ok(())
}

/// Runs the idle/AFK tracker on its own thread. Fails softly: if the
/// compositor or protocol is unavailable, window tracking keeps working and
/// no AFK bucket is written.
pub fn run_afk(
    aw: AwClient,
    bucket_id: String,
    hostname: String,
    timeout_secs: u64,
    heartbeat_secs: f64,
    stop: Arc<AtomicBool>,
) {
    if let Err(e) = run_inner(
        &aw,
        &bucket_id,
        &hostname,
        timeout_secs,
        heartbeat_secs,
        &stop,
    ) {
        eprintln!("[activity-tracker] idle detection unavailable: {e}");
    }
}
