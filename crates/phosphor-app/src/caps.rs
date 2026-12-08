//! What the window system of this session lets the app do.
//!
//! Decided once, when the main window is created, and read everywhere a
//! feature depends on it. The rule: the app never offers a control that the
//! window system will ignore. On native Wayland a client cannot place,
//! raise, stack or focus its own toplevel (winit 0.30 implements those calls
//! as no-ops there), so the controls that need them are hidden or say why.
//!
//! `has_layer_shell` is the door for float mode: a `wlr-layer-shell` surface
//! is the one way a Wayland client can sit above a fullscreen window.

use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Window;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    X11,
    Wayland,
    /// Anything else winit can open a window on. Treated as fully capable.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caps {
    pub backend: Backend,
    /// `set_outer_position` and `outer_position` work.
    pub can_position: bool,
    /// `set_window_level(AlwaysOnTop)` works.
    pub can_stack: bool,
    /// `_NET_WORKAREA` describes the space this window lives in.
    pub has_workarea: bool,
    /// `focus_window` and un-minimize work.
    pub can_focus: bool,
    /// The compositor offers `zwlr_layer_shell_v1`.
    pub has_layer_shell: bool,
}

impl Caps {
    /// Before a window exists. Nothing is promised.
    pub(crate) const NONE: Caps = Caps {
        backend: Backend::Other,
        can_position: false,
        can_stack: false,
        has_workarea: false,
        can_focus: false,
        has_layer_shell: false,
    };

    pub(crate) const fn decide(backend: Backend, layer_shell_offered: bool) -> Caps {
        let wayland = matches!(backend, Backend::Wayland);
        Caps {
            backend,
            can_position: !wayland,
            can_stack: !wayland,
            has_workarea: matches!(backend, Backend::X11),
            can_focus: !wayland,
            has_layer_shell: wayland && layer_shell_offered,
        }
    }

    pub(crate) fn detect(window: &Window) -> Caps {
        let backend = match window.display_handle().map(|handle| handle.as_raw()) {
            Ok(RawDisplayHandle::Wayland(_)) => Backend::Wayland,
            Ok(RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_)) => Backend::X11,
            _ => Backend::Other,
        };
        let layer_shell_offered = backend == Backend::Wayland
            && wayland_offers("zwlr_layer_shell_v1");
        Caps::decide(backend, layer_shell_offered)
    }

    /// What the pin control (the button, the menu row, P) does here.
    pub(crate) const fn pin(&self) -> Pin {
        if self.can_stack {
            Pin::Stack
        } else if self.has_layer_shell {
            Pin::Float
        } else {
            Pin::Refused("This compositor decides window stacking. An app cannot pin itself here.")
        }
    }
}

/// The one control that keeps Phosphor above other windows, by session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pin {
    /// the window manager stacks the window itself (X11)
    Stack,
    /// a Wayland window cannot raise itself: the float sits above instead
    Float,
    /// neither: the control is shown disabled, with this reason
    Refused(&'static str),
}

impl Pin {
    /// The control's label, with its key.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Pin::Float => "Float over games  (P)",
            Pin::Stack | Pin::Refused(_) => "Pin above  (P)",
        }
    }

    /// The hover line: what it does, or why it cannot.
    pub(crate) const fn hint(self) -> &'static str {
        match self {
            Pin::Stack => "Keeps Phosphor over every other window",
            Pin::Float => "The scope alone, above a fullscreen game. Clicks pass through it.",
            Pin::Refused(why) => why,
        }
    }
}

/// One registry roundtrip on a private connection: does the compositor
/// advertise this global? False when there is no Wayland session.
fn wayland_offers(interface: &str) -> bool {
    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::wl_registry;
    use wayland_client::{Connection, Dispatch, QueueHandle};

    struct Probe;
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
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

    let Ok(connection) = Connection::connect_to_env() else {
        return false;
    };
    let Ok((globals, _queue)) = registry_queue_init::<Probe>(&connection) else {
        return false;
    };
    globals
        .contents()
        .with_list(|list| list.iter().any(|global| global.interface == interface))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x11_can_do_everything_but_layer_shell() {
        let caps = Caps::decide(Backend::X11, true);
        assert!(caps.can_position && caps.can_stack && caps.can_focus);
        assert!(caps.has_workarea);
        assert!(!caps.has_layer_shell, "layer-shell is a Wayland protocol");
        assert_eq!(caps.pin(), Pin::Stack);
    }

    #[test]
    fn wayland_promises_nothing_it_cannot_do() {
        let caps = Caps::decide(Backend::Wayland, false);
        assert!(!caps.can_position && !caps.can_stack && !caps.can_focus);
        assert!(!caps.has_workarea && !caps.has_layer_shell);
        assert!(matches!(caps.pin(), Pin::Refused(why) if !why.is_empty()));
        assert_eq!(caps.pin().hint(), "This compositor decides window stacking. An app cannot pin itself here.");
    }

    #[test]
    fn wayland_with_layer_shell_points_at_float() {
        let caps = Caps::decide(Backend::Wayland, true);
        assert!(caps.has_layer_shell && !caps.can_stack);
        // the control is live there and says what it will really do
        assert_eq!(caps.pin(), Pin::Float);
        assert!(caps.pin().label().starts_with("Float"));
    }

    // Checked at compile time: with no window, nothing is promised.
    const _: () = assert!(
        !Caps::NONE.can_position
            && !Caps::NONE.can_stack
            && !Caps::NONE.can_focus
            && !Caps::NONE.has_layer_shell
    );

    #[test]
    fn probe_without_a_wayland_session_is_false() {
        // The gates run with WAYLAND_DISPLAY unset. With a session present
        // the answer depends on the compositor, so only the absent case is
        // asserted.
        if std::env::var_os("WAYLAND_DISPLAY").is_none()
            && std::env::var_os("WAYLAND_SOCKET").is_none()
        {
            assert!(!wayland_offers("zwlr_layer_shell_v1"));
        }
    }
}
