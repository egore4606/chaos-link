//! The connection to the speakers. Opening it takes a noticeable moment, so it stays open while
//! friends are in the room and a sound can start at once.

use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{OutputStream, OutputStreamHandle};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

/// Without use the connection is closed: an open one keeps the PC from going to sleep. Longer than
/// any single sound.
const IDLE: Duration = Duration::from_secs(60);
/// A connection can break without telling, for example when the format of the device changes.
const RENEW_AFTER: Duration = Duration::from_secs(300);

type Reply = mpsc::Sender<Option<OutputStreamHandle>>;

static THREAD: Mutex<Option<mpsc::Sender<Reply>>> = Mutex::new(None);
static IN_USE: AtomicUsize = AtomicUsize::new(0);

/// While this exists the connection is not renewed.
pub struct InUse;

impl InUse {
    fn new() -> Self {
        IN_USE.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        IN_USE.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Open {
    device: String,
    since: Instant,
    // The sound stops when this is dropped.
    _stream: OutputStream,
    handle: OutputStreamHandle,
}

fn default_device() -> Option<String> {
    rodio::cpal::default_host()
        .default_output_device()?
        .name()
        .ok()
}

fn serve(requests: &mpsc::Receiver<Reply>) {
    let mut open: Option<Open> = None;
    loop {
        match requests.recv_timeout(IDLE) {
            Ok(reply) => {
                let device = default_device();
                let busy = IN_USE.load(Ordering::Acquire) > 1;
                let usable = open.as_ref().is_some_and(|open| {
                    Some(&open.device) == device.as_ref()
                        && (busy || open.since.elapsed() < RENEW_AFTER)
                });
                if !usable {
                    // The old connection goes first: some devices allow only one.
                    drop(open.take());
                    open = device.and_then(|device| {
                        let (stream, handle) = OutputStream::try_default().ok()?;
                        Some(Open {
                            device,
                            since: Instant::now(),
                            _stream: stream,
                            handle,
                        })
                    });
                }
                let _ = reply.send(open.as_ref().map(|open| open.handle.clone()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if IN_USE.load(Ordering::Acquire) == 0 {
                    open = None;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn request(reply: Reply) {
    let mut slot = THREAD.lock().unwrap_or_else(|e| e.into_inner());
    let sender = slot.get_or_insert_with(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("chaos-audio".to_string())
            .spawn(move || serve(&rx));
        tx
    });
    if sender.send(reply).is_err() {
        *slot = None;
    }
}

/// `None` on a PC without speakers. Keep the second value for as long as the sound plays.
pub fn output() -> Option<(OutputStreamHandle, InUse)> {
    let in_use = InUse::new();
    let (tx, rx) = mpsc::channel();
    request(tx);
    let handle = rx.recv_timeout(Duration::from_secs(5)).ok()??;
    Some((handle, in_use))
}

/// Opens the connection ahead of the first sound, and keeps it open when called again and again.
pub fn warm_up() {
    let (tx, _) = mpsc::channel();
    request(tx);
}
