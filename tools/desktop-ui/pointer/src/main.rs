// SPDX-License-Identifier: GPL-3.0-or-later
// Private transport for desktop-ui. The public wrapper owns the JSON contract.
use std::{os::unix::net::UnixStream, time::{Duration, Instant}};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop, protocol::{wl_pointer, wl_registry}};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

#[derive(Default)]
struct State { manager: Option<ZwlrVirtualPointerManagerV1> }
impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry,
             event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        if let wl_registry::Event::Global { name, interface, version } = event
            && interface == "zwlr_virtual_pointer_manager_v1" {
            state.manager = Some(registry.bind(name, version.min(2), qh, ()));
        }
    }
}
delegate_noop!(State: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ignore ZwlrVirtualPointerV1);

#[derive(Debug, PartialEq)]
enum Action { Move, Click(u32), Drag(u32, u32), Scroll(i32) }

#[derive(Debug)]
struct Args {
    socket: String,
    x: u32, y: u32, width: u32, height: u32,
    action: Action,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    const USAGE: &str = "usage: desktop-ui-pointer SOCKET X Y WIDTH HEIGHT move|left|right|middle|drag X2 Y2|scroll STEPS";
    if !(6..=8).contains(&args.len()) { return Err(USAGE.into()); }
    let number = |index: usize| args[index].parse::<u32>()
        .map_err(|_| "coordinates and bounds must be nonnegative 32-bit integers".to_string());
    let (x, y, width, height) = (number(1)?, number(2)?, number(3)?, number(4)?);
    if width == 0 || height == 0 || x >= width || y >= height {
        return Err("pointer position must lie inside the output bounds".into());
    }
    let action = match args[5].as_str() {
        "scroll" if args.len() == 7 => {
            let steps = args[6].parse::<i32>()
                .map_err(|_| "scroll steps must be an integer".to_string())?;
            if steps == 0 || !(-100..=100).contains(&steps) {
                return Err("scroll steps must be nonzero and between -100 and 100".into());
            }
            Action::Scroll(steps)
        }
        "drag" if args.len() == 8 => {
            let (end_x, end_y) = (number(6)?, number(7)?);
            if end_x >= width || end_y >= height {
                return Err("drag endpoint must lie inside the output bounds".into());
            }
            Action::Drag(end_x, end_y)
        }
        "move" if args.len() == 6 => Action::Move,
        "left" if args.len() == 6 => Action::Click(272),
        "right" if args.len() == 6 => Action::Click(273),
        "middle" if args.len() == 6 => Action::Click(274),
        _ => return Err(USAGE.into()),
    };
    Ok(Args { socket: args[0].clone(), x, y, width, height, action })
}

struct Clock { started: Instant, last: u32 }
impl Clock {
    fn new() -> Self { Self { started: Instant::now(), last: 0 } }
    fn tick(&mut self) -> u32 {
        self.last = self.last.saturating_add(1)
            .max(self.started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32);
        self.last
    }
}

const DRAG_STEPS: u32 = 24;
fn interpolate(start: u32, end: u32, step: u32) -> u32 {
    (i64::from(start) + (i64::from(end) - i64::from(start))
        * i64::from(step) / i64::from(DRAG_STEPS)) as u32
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args(&std::env::args().skip(1).collect::<Vec<_>>())?;
    let Args { x, y, width, height, .. } = args;
    // Connect directly, never inherit a different compositor's WAYLAND_SOCKET fd.
    let connection = Connection::from_socket(UnixStream::connect(&args.socket)?)?;
    let mut queue = connection.new_event_queue();
    let qh = queue.handle();
    let _registry = connection.display().get_registry(&qh, ());
    let mut state = State::default();
    queue.roundtrip(&mut state)?;
    let manager = state.manager.as_ref().ok_or("compositor lacks the virtual-pointer protocol")?;
    let pointer = manager.create_virtual_pointer(None, &qh, ());
    queue.roundtrip(&mut state)?;
    // A headless seat first gains pointer capability here. Give the target time
    // to bind wl_pointer before motion, then time to cache its entered position.
    std::thread::sleep(Duration::from_millis(180));
    let mut clock = Clock::new();
    pointer.motion_absolute(clock.tick(), x, y, width, height);
    pointer.frame();
    queue.roundtrip(&mut state)?;
    std::thread::sleep(Duration::from_millis(80));
    if let Action::Scroll(steps) = args.action {
        pointer.axis_source(wl_pointer::AxisSource::Wheel);
        pointer.axis_discrete(clock.tick(), wl_pointer::Axis::VerticalScroll,
            f64::from(steps) * 15.0, steps);
        pointer.frame();
        queue.roundtrip(&mut state)?;
    } else if args.action != Action::Move {
        let button = match args.action { Action::Click(button) => button, _ => 272 };
        pointer.button(clock.tick(), button, wl_pointer::ButtonState::Pressed);
        pointer.frame();
        // Attempt release even if a roundtrip fails during the held gesture.
        let gesture = (|| -> Result<(), Box<dyn std::error::Error>> {
            queue.roundtrip(&mut state)?;
            match args.action {
                Action::Drag(end_x, end_y) => {
                    for step in 1..=DRAG_STEPS {
                        std::thread::sleep(Duration::from_millis(16));
                        pointer.motion_absolute(clock.tick(), interpolate(x, end_x, step),
                            interpolate(y, end_y, step), width, height);
                        pointer.frame();
                        queue.roundtrip(&mut state)?;
                    }
                }
                _ => std::thread::sleep(Duration::from_millis(80)),
            }
            Ok(())
        })();
        pointer.button(clock.tick(), button, wl_pointer::ButtonState::Released);
        pointer.frame();
        let released = queue.roundtrip(&mut state);
        gesture?;
        released?;
    }
    std::thread::sleep(Duration::from_millis(160));
    pointer.destroy();
    queue.roundtrip(&mut state)?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => { eprintln!("{error}"); std::process::ExitCode::from(4) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(tail: &str) -> Result<Args, String> {
        parse_args(&format!("/absent.sock {tail}").split_whitespace()
            .map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn existing_pointer_commands_keep_their_buttons() {
        for (name, action) in [("move", Action::Move), ("left", Action::Click(272)),
            ("right", Action::Click(273)), ("middle", Action::Click(274))] {
            assert_eq!(parse(&format!("10 20 100 200 {name}")).unwrap().action, action);
        }
    }

    #[test]
    fn scroll_steps_are_signed_bounded_and_have_exact_arity() {
        assert_eq!(parse("10 20 100 200 scroll -4").unwrap().action, Action::Scroll(-4));
        assert_eq!(parse("10 20 100 200 scroll 4").unwrap().action, Action::Scroll(4));
        for tail in ["scroll", "scroll 0", "scroll 101", "scroll -101", "scroll NaN",
            "scroll 1.5", "scroll 4 extra", "move 4"] {
            assert!(parse(&format!("10 20 100 200 {tail}")).is_err());
        }
    }

    #[test]
    fn drag_checks_both_endpoints_and_arity_before_connection() {
        assert_eq!(parse("0 0 100 200 drag 99 199").unwrap().action, Action::Drag(99, 199));
        for input in ["0 0 100 200 drag", "0 0 100 200 drag 99",
            "0 0 100 200 drag 99 199 extra", "0 0 100 200 left 99 199",
            "100 0 100 200 drag 1 1", "0 200 100 200 drag 1 1",
            "0 0 100 200 drag 100 1", "0 0 100 200 drag 1 200",
            "0 0 100 200 drag -1 1", "0 0 100 200 drag abc 1",
            "0 0 100 200 drag 4294967296 1", "0 0 0 200 drag 0 1"] {
            assert!(parse(input).is_err(), "accepted {input}");
        }
    }

    #[test]
    fn drag_interpolation_reaches_endpoints_without_unsigned_underflow() {
        for (start, end) in [(0, u32::MAX), (u32::MAX, 0), (30, 30), (99, 1)] {
            assert_eq!(interpolate(start, end, 0), start);
            assert_eq!(interpolate(start, end, DRAG_STEPS), end);
            let points = (0..=DRAG_STEPS).map(|step| interpolate(start, end, step)).collect::<Vec<_>>();
            assert!(points.windows(2).all(|p| if start <= end { p[0] <= p[1] } else { p[0] >= p[1] }));
        }
    }

    #[test]
    fn timestamps_increase_even_within_one_millisecond() {
        let mut clock = Clock::new();
        let times = (0..100).map(|_| clock.tick()).collect::<Vec<_>>();
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
