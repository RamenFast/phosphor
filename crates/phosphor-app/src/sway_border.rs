//! The mini's Sway border (Ben, 2026-12-08: the 2 px border "helps with
//! making sure it's lined up correctly, but after I've set it in place it's
//! kinda ugly/unnecessary", and "Definitely want the mini player to have that
//! intelligent border behavior").
//!
//! Our compositor keeps a server-side border on every floating window
//! (swayfx-nexus 68ff16f2), the mini included, and the mini's request for no
//! decorations does not change that. So the mini asks Sway itself: `border
//! none` on its own container while it is the mini, and the border it wore
//! before when it leaves. The mini then draws its own frame
//! (`on_picture::place_frame`): lit while it is new, moved or sized, a faint
//! glow under the pointer, faded once it is set.
//!
//! Away from Sway (no `SWAYSOCK`), or when Sway's tree has no view with our
//! pid, nothing is asked and nothing changes. The asking happens on one worker
//! thread, in order, so the frame loop never waits on a socket.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

const MAGIC: &[u8; 6] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_TREE: u32 = 4;
/// After the mini asks, its container is watched this many times, this far
/// apart, and its border taken off whenever it has one.
const LOOKS: u32 = 20;
const LOOK_GAP: Duration = Duration::from_millis(100);
const TIMEOUT: Duration = Duration::from_millis(500);

/// One i3-ipc message: the magic, the payload's length and the message type,
/// both little-endian u32 here (native order, and every host we build is LE).
pub(crate) fn encode(kind: u32, payload: &str) -> Vec<u8> {
    let mut message = Vec::with_capacity(14 + payload.len());
    message.extend_from_slice(MAGIC);
    message.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    message.extend_from_slice(&kind.to_le_bytes());
    message.extend_from_slice(payload.as_bytes());
    message
}

fn ask(socket: &str, kind: u32, payload: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.write_all(&encode(kind, payload))?;
    let mut head = [0u8; 14];
    stream.read_exact(&mut head)?;
    if &head[..6] != MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not an i3-ipc reply"));
    }
    let length = u32::from_le_bytes([head[6], head[7], head[8], head[9]]) as usize;
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body)?;
    String::from_utf8(body).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Our container and the border it wore, to give it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Border {
    pub(crate) id: i64,
    pub(crate) style: String,
    pub(crate) width: i64,
}

/// The view in Sway's tree whose pid is ours, tiled or floating.
pub(crate) fn find_own(node: &serde_json::Value, pid: u32) -> Option<Border> {
    if node.get("pid").and_then(serde_json::Value::as_u64) == Some(u64::from(pid)) {
        return Some(Border {
            id: node.get("id")?.as_i64()?,
            style: node.get("border")?.as_str()?.to_string(),
            width: node.get("current_border_width").and_then(serde_json::Value::as_i64)
                .unwrap_or(0),
        });
    }
    ["nodes", "floating_nodes"].iter()
        .filter_map(|key| node.get(key).and_then(serde_json::Value::as_array))
        .flatten()
        .find_map(|child| find_own(child, pid))
}

pub(crate) fn hide_command(id: i64) -> String {
    format!("[con_id={id}] border none")
}

pub(crate) fn restore_command(border: &Border) -> String {
    match border.style.as_str() {
        "none" | "csd" => format!("[con_id={}] border {}", border.id, border.style),
        style => format!("[con_id={}] border {} {}", border.id, style, border.width),
    }
}

/// A RUN_COMMAND reply is one `{success}` per command.
pub(crate) fn succeeded(reply: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(reply).ok()
        .and_then(|value| value.as_array().cloned())
        .is_some_and(|results| !results.is_empty() && results.iter().all(|result| {
            result.get("success").and_then(serde_json::Value::as_bool) == Some(true)
        }))
}

enum Want {
    Hide,
    Restore,
}

/// The worker's handle. `hidden` is true while Sway has taken the border off.
pub(crate) struct SwayBorder {
    wants: mpsc::Sender<Want>,
    hidden: Arc<AtomicBool>,
}

impl SwayBorder {
    /// None away from Sway.
    pub(crate) fn start() -> Option<Self> {
        let socket = std::env::var("SWAYSOCK").ok().filter(|socket| !socket.is_empty())?;
        let (wants, inbox) = mpsc::channel();
        let hidden = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&hidden);
        std::thread::Builder::new()
            .name("sway-border".into())
            .spawn(move || work(&socket, &inbox, &flag))
            .ok()?;
        Some(Self { wants, hidden })
    }

    pub(crate) fn hide(&self) {
        let _ = self.wants.send(Want::Hide);
    }

    pub(crate) fn restore(&self) {
        let _ = self.wants.send(Want::Restore);
    }

    pub(crate) fn hidden(&self) -> bool {
        self.hidden.load(Ordering::Acquire)
    }
}

fn own(socket: &str, pid: u32) -> Option<Border> {
    let tree = ask(socket, GET_TREE, "").ok()?;
    find_own(&serde_json::from_str(&tree).ok()?, pid)
}

fn work(socket: &str, inbox: &mpsc::Receiver<Want>, hidden: &AtomicBool) {
    let pid = std::process::id();
    // the border the container wore before the mini, to give back
    let mut saved: Option<Border> = None;
    while let Ok(want) = inbox.recv() {
        match want {
            Want::Hide => {
                // Watched for a while, not looked at once: a start straight
                // into the mini maps with no border (`none`) and gets its
                // rule's `border pixel 2` a moment later (seen on the stage,
                // 2026-12-08 13:51), and a view not mapped yet is not there.
                for look in 1..=LOOKS {
                    if let Some(found) = own(socket, pid)
                        && found.style != "none"
                    {
                        take_off(socket, &found, &mut saved, hidden);
                    }
                    if look == LOOKS {
                        break;
                    }
                    match inbox.recv_timeout(LOOK_GAP) {
                        Ok(Want::Restore) => {
                            give_back(socket, &mut saved, hidden);
                            break;
                        }
                        Ok(Want::Hide) | Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            }
            Want::Restore => give_back(socket, &mut saved, hidden),
        }
    }
}

fn take_off(socket: &str, found: &Border, saved: &mut Option<Border>, hidden: &AtomicBool) {
    match ask(socket, RUN_COMMAND, &hide_command(found.id)) {
        Ok(reply) if succeeded(&reply) => {
            // a rule that put the border back does not replace the one
            // the window wore before
            saved.get_or_insert_with(|| found.clone());
            hidden.store(true, Ordering::Release);
        }
        Ok(reply) => eprintln!("[phosphor] sway refused the mini's border: {reply}"),
        Err(error) => eprintln!("[phosphor] sway border: {error}"),
    }
}

fn give_back(socket: &str, saved: &mut Option<Border>, hidden: &AtomicBool) {
    if let Some(border) = saved.take()
        && let Err(error) = ask(socket, RUN_COMMAND, &restore_command(&border))
    {
        eprintln!("[phosphor] sway border: {error}");
    }
    hidden.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_magic_length_type_payload() {
        let message = encode(RUN_COMMAND, "[con_id=7] border none");
        assert_eq!(&message[..6], b"i3-ipc");
        assert_eq!(u32::from_le_bytes(message[6..10].try_into().unwrap()), 22);
        assert_eq!(u32::from_le_bytes(message[10..14].try_into().unwrap()), 0);
        assert_eq!(&message[14..], b"[con_id=7] border none");
        assert_eq!(encode(GET_TREE, "").len(), 14);
    }

    #[test]
    fn our_view_is_found_by_pid_among_floating_nodes() {
        let tree: serde_json::Value = serde_json::from_str(r#"{"id":1,"nodes":[
            {"id":2,"nodes":[{"id":3,"pid":10,"border":"pixel","current_border_width":2}],
             "floating_nodes":[{"id":42,"pid":77,"border":"pixel","current_border_width":2,
                                "app_id":"phosphor"}]}]}"#).unwrap();
        assert_eq!(find_own(&tree, 77),
                   Some(Border { id: 42, style: "pixel".into(), width: 2 }));
        assert_eq!(find_own(&tree, 10).map(|border| border.id), Some(3));
        assert_eq!(find_own(&tree, 99), None);
    }

    #[test]
    fn the_border_goes_back_as_it_was() {
        let pixel = Border { id: 42, style: "pixel".into(), width: 2 };
        assert_eq!(hide_command(42), "[con_id=42] border none");
        assert_eq!(restore_command(&pixel), "[con_id=42] border pixel 2");
        let normal = Border { id: 5, style: "normal".into(), width: 3 };
        assert_eq!(restore_command(&normal), "[con_id=5] border normal 3");
        let csd = Border { id: 5, style: "csd".into(), width: 0 };
        assert_eq!(restore_command(&csd), "[con_id=5] border csd");
    }

    #[test]
    fn a_reply_succeeds_only_when_every_command_did() {
        assert!(succeeded(r#"[{"success":true}]"#));
        assert!(!succeeded(r#"[{"success":false,"error":"No matching node"}]"#));
        assert!(!succeeded(r#"[{"success":true},{"success":false}]"#));
        assert!(!succeeded("[]"));
        assert!(!succeeded("not json"));
    }
}
