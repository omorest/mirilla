//! Mouse handling shared by the selection overlay and the region editor.

use mirilla_core::Point;
use mirilla_core::selection::{EditMode, Handle, Hit, SelectionInput};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::window::CursorIcon;

/// The selection input for a mouse event, if it is one. Keeps `cursor` up to date.
/// `origin` is the window's top-left in the selection's coordinates.
pub fn selection_input(
    event: &WindowEvent,
    cursor: &mut Point,
    scale: f64,
    origin: Point,
) -> Option<SelectionInput> {
    match event {
        WindowEvent::CursorMoved { position, .. } => {
            let p = position.to_logical::<f64>(scale);
            *cursor = Point::new(origin.x + p.x, origin.y + p.y);
            Some(SelectionInput::Move(*cursor))
        }
        WindowEvent::MouseInput {
            state,
            button: MouseButton::Left,
            ..
        } => Some(match state {
            ElementState::Pressed => SelectionInput::Press(*cursor),
            ElementState::Released => SelectionInput::Release(*cursor),
        }),
        _ => None,
    }
}

pub fn cursor_for(mode: EditMode, hit: Hit) -> CursorIcon {
    match (mode, hit) {
        (_, Hit::Handle(Handle::N | Handle::S)) => CursorIcon::NsResize,
        (_, Hit::Handle(Handle::E | Handle::W)) => CursorIcon::EwResize,
        (_, Hit::Handle(Handle::NE | Handle::SW)) => CursorIcon::NeswResize,
        (_, Hit::Handle(Handle::NW | Handle::SE)) => CursorIcon::NwseResize,
        (EditMode::Free | EditMode::Move, Hit::Inside) => CursorIcon::Move,
        (EditMode::Free, Hit::ConfirmButton | Hit::CancelButton) => CursorIcon::Pointer,
        (EditMode::Free, Hit::Outside) => CursorIcon::Crosshair,
        _ => CursorIcon::Default,
    }
}
