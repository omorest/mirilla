//! What happens while sharing, as plain state: the active tool, the shared region and when
//! the capture has to follow it. The windows report what the user does as [`Input`]s and
//! carry out the [`Effect`]s they get back. No windows and no OS here, so the rules are tested.

use std::time::{Duration, Instant};

use crate::geometry::Rect;
use crate::selection::EditMode;
use crate::toolbar::{Tool, Toolbar, ToolbarAction, ToolbarItem};

/// Don't reconfigure the capture more often than this while dragging.
pub const CAPTURE_UPDATE_INTERVAL: Duration = Duration::from_millis(33);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    ToolbarClick(ToolbarItem),
    /// Esc or Enter in a tool's window, or Esc on the menu.
    LeaveTool,
    /// The region changed in the middle of a drag.
    RegionDragged(Rect),
    /// The drag ended.
    RegionReleased(Rect),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    /// The menu changed: place and redraw it.
    UpdateToolbar,
    /// Open the region editor, or switch it to this mode.
    ShowEditor(EditMode),
    CloseEditor,
    /// Whether the drawing layer takes the mouse.
    SetDrawing(bool),
    /// Make the drawing layer part of what is shared. Report success with
    /// [`ShareSession::drawing_included`]; until then it is asked again.
    IncludeDrawingInCapture,
    ClearDrawing,
    SetFade(bool),
    /// The region moved: place every window around it.
    PlaceWindows(Rect),
    /// Tell the capture backend the region to capture.
    UpdateCapture(Rect),
    Quit,
}

pub struct ShareSession {
    toolbar: Toolbar,
    region: Rect,
    drawing_included: bool,
    /// The capture still has an older region.
    capture_stale: bool,
    last_capture_update: Option<Instant>,
}

impl ShareSession {
    pub fn new(region: Rect, fade: bool) -> Self {
        Self {
            toolbar: Toolbar::with_fade(fade),
            region,
            drawing_included: false,
            capture_stale: false,
            last_capture_update: None,
        }
    }

    pub fn toolbar(&self) -> &Toolbar {
        &self.toolbar
    }

    pub fn tool(&self) -> Option<Tool> {
        self.toolbar.tool()
    }

    /// The shared region, in display-local points.
    pub fn region(&self) -> Rect {
        self.region
    }

    pub fn drawing_included(&mut self) {
        self.drawing_included = true;
    }

    pub fn handle(&mut self, input: Input, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        match input {
            Input::ToolbarClick(item) => {
                let action = self.toolbar.click(item);
                effects.push(Effect::UpdateToolbar);
                match action {
                    ToolbarAction::Relayout => {}
                    ToolbarAction::Stop => effects.push(Effect::Quit),
                    ToolbarAction::ClearDrawing => effects.push(Effect::ClearDrawing),
                    ToolbarAction::SetFade(fade) => effects.push(Effect::SetFade(fade)),
                    ToolbarAction::SetTool(tool) => self.switch_tool(tool, now, &mut effects),
                }
            }
            Input::LeaveTool => {
                self.toolbar.clear_tool();
                effects.push(Effect::UpdateToolbar);
                self.switch_tool(None, now, &mut effects);
            }
            Input::RegionDragged(region) => self.set_region(region, false, now, &mut effects),
            Input::RegionReleased(region) => self.set_region(region, true, now, &mut effects),
        }
        effects
    }

    fn switch_tool(&mut self, tool: Option<Tool>, now: Instant, effects: &mut Vec<Effect>) {
        match tool.map(|t| (t, t.edit_mode())) {
            Some((_, Some(mode))) => {
                effects.push(Effect::SetDrawing(false));
                effects.push(Effect::ShowEditor(mode));
            }
            other => {
                // Leaving the editor: the capture must catch up with the last drag.
                effects.push(Effect::CloseEditor);
                self.sync_capture(true, now, effects);
                let drawing = other.is_some();
                if drawing && !self.drawing_included {
                    effects.push(Effect::IncludeDrawingInCapture);
                }
                effects.push(Effect::SetDrawing(drawing));
            }
        }
    }

    fn set_region(&mut self, region: Rect, last: bool, now: Instant, effects: &mut Vec<Effect>) {
        if region != self.region {
            self.region = region;
            self.capture_stale = true;
            effects.push(Effect::PlaceWindows(region));
        }
        self.sync_capture(last, now, effects);
    }

    fn sync_capture(&mut self, force: bool, now: Instant, effects: &mut Vec<Effect>) {
        if !self.capture_stale {
            return;
        }
        let too_soon = self
            .last_capture_update
            .is_some_and(|t| now.saturating_duration_since(t) < CAPTURE_UPDATE_INTERVAL);
        if too_soon && !force {
            return;
        }
        effects.push(Effect::UpdateCapture(self.region));
        self.capture_stale = false;
        self.last_capture_update = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Rect = Rect::new(100.0, 100.0, 400.0, 300.0);

    fn session() -> ShareSession {
        ShareSession::new(START, false)
    }

    fn click(s: &mut ShareSession, item: ToolbarItem) -> Vec<Effect> {
        s.handle(Input::ToolbarClick(item), Instant::now())
    }

    fn moved(dx: f64) -> Rect {
        Rect::new(START.x + dx, START.y, START.width, START.height)
    }

    #[test]
    fn draw_takes_the_mouse_and_joins_the_capture() {
        let mut s = session();
        let effects = click(&mut s, ToolbarItem::Draw);
        assert_eq!(s.tool(), Some(Tool::Draw));
        assert_eq!(
            effects,
            [
                Effect::UpdateToolbar,
                Effect::CloseEditor,
                Effect::IncludeDrawingInCapture,
                Effect::SetDrawing(true),
            ]
        );
    }

    #[test]
    fn drawing_layer_is_included_until_it_works_then_never_again() {
        let mut s = session();
        click(&mut s, ToolbarItem::Draw);
        click(&mut s, ToolbarItem::Draw);
        // The window couldn't include it the first time: ask again.
        assert!(click(&mut s, ToolbarItem::Draw).contains(&Effect::IncludeDrawingInCapture));
        s.drawing_included();
        click(&mut s, ToolbarItem::Draw);
        assert!(!click(&mut s, ToolbarItem::Draw).contains(&Effect::IncludeDrawingInCapture));
    }

    #[test]
    fn move_and_resize_share_the_editor() {
        let mut s = session();
        assert_eq!(
            click(&mut s, ToolbarItem::Move),
            [
                Effect::UpdateToolbar,
                Effect::SetDrawing(false),
                Effect::ShowEditor(EditMode::Move),
            ]
        );
        assert!(click(&mut s, ToolbarItem::Resize).contains(&Effect::ShowEditor(EditMode::Resize)));
        assert_eq!(s.tool(), Some(Tool::Resize));
    }

    #[test]
    fn clicking_the_active_tool_leaves_it() {
        let mut s = session();
        click(&mut s, ToolbarItem::Move);
        let effects = click(&mut s, ToolbarItem::Move);
        assert_eq!(s.tool(), None);
        assert_eq!(
            effects,
            [
                Effect::UpdateToolbar,
                Effect::CloseEditor,
                Effect::SetDrawing(false),
            ]
        );
    }

    #[test]
    fn leave_tool_is_the_same_from_any_window() {
        for tool in [ToolbarItem::Draw, ToolbarItem::Move, ToolbarItem::Resize] {
            let mut s = session();
            click(&mut s, tool);
            let effects = s.handle(Input::LeaveTool, Instant::now());
            assert_eq!(s.tool(), None);
            assert!(!s.toolbar().is_active(tool));
            assert_eq!(
                effects,
                [
                    Effect::UpdateToolbar,
                    Effect::CloseEditor,
                    Effect::SetDrawing(false),
                ]
            );
        }
    }

    #[test]
    fn collapsing_the_menu_leaves_the_tool() {
        let mut s = session();
        click(&mut s, ToolbarItem::Toggle);
        click(&mut s, ToolbarItem::Draw);
        let effects = click(&mut s, ToolbarItem::Toggle);
        assert_eq!(s.tool(), None);
        assert!(effects.contains(&Effect::SetDrawing(false)));
    }

    #[test]
    fn dragging_moves_the_windows_every_time_but_the_capture_at_most_every_interval() {
        let mut s = session();
        let t0 = Instant::now();
        let step = CAPTURE_UPDATE_INTERVAL / 3;

        assert_eq!(
            s.handle(Input::RegionDragged(moved(1.0)), t0),
            [
                Effect::PlaceWindows(moved(1.0)),
                Effect::UpdateCapture(moved(1.0)),
            ]
        );
        assert_eq!(
            s.handle(Input::RegionDragged(moved(2.0)), t0 + step),
            [Effect::PlaceWindows(moved(2.0))]
        );
        assert_eq!(
            s.handle(Input::RegionDragged(moved(3.0)), t0 + step * 4),
            [
                Effect::PlaceWindows(moved(3.0)),
                Effect::UpdateCapture(moved(3.0)),
            ]
        );
        assert_eq!(s.region(), moved(3.0));
    }

    #[test]
    fn releasing_the_drag_always_brings_the_capture_up_to_date() {
        let mut s = session();
        let t0 = Instant::now();
        s.handle(Input::RegionDragged(moved(1.0)), t0);
        s.handle(Input::RegionDragged(moved(2.0)), t0);
        assert_eq!(
            s.handle(Input::RegionReleased(moved(2.0)), t0),
            [Effect::UpdateCapture(moved(2.0))]
        );
        // Nothing left to do.
        assert_eq!(s.handle(Input::RegionReleased(moved(2.0)), t0), []);
    }

    #[test]
    fn an_unchanged_region_does_nothing() {
        let mut s = session();
        assert_eq!(s.handle(Input::RegionDragged(START), Instant::now()), []);
    }

    #[test]
    fn leaving_the_editor_flushes_a_throttled_region() {
        let mut s = session();
        let t0 = Instant::now();
        click(&mut s, ToolbarItem::Move);
        s.handle(Input::RegionDragged(moved(1.0)), t0);
        s.handle(Input::RegionDragged(moved(2.0)), t0);
        let effects = s.handle(Input::LeaveTool, t0);
        assert!(effects.contains(&Effect::UpdateCapture(moved(2.0))));
    }

    #[test]
    fn menu_actions_that_are_not_tools() {
        let mut s = session();
        assert_eq!(
            click(&mut s, ToolbarItem::Clear),
            [Effect::UpdateToolbar, Effect::ClearDrawing]
        );
        assert_eq!(
            click(&mut s, ToolbarItem::Fade),
            [Effect::UpdateToolbar, Effect::SetFade(true)]
        );
        assert_eq!(
            click(&mut s, ToolbarItem::Stop),
            [Effect::UpdateToolbar, Effect::Quit]
        );
        assert_eq!(click(&mut s, ToolbarItem::Toggle), [Effect::UpdateToolbar]);
    }
}
