//! Floating menu shown next to the shared region.
//!
//! Collapsed it's a single `⋯` button; tapping it expands to the tools
//! (Draw, Fixed/Fading drawings, Clear drawing, Move, Resize, Stop). Pure layout + state; the UI only draws and forwards clicks.
//! Coordinates are logical points local to the toolbar window.

use crate::geometry::{Point, Rect, Size};
use crate::selection::EditMode;

pub const BUTTON: f64 = 32.0;
pub const PAD: f64 = 4.0;
/// Gap between the region's border and the toolbar.
pub const GAP: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarItem {
    /// `⋯`: expand / collapse.
    Toggle,
    Draw,
    /// Toggle drawings between fixed (pin) and fading after a while (timer).
    Fade,
    /// Erase all drawings.
    Clear,
    Move,
    Resize,
    Stop,
}

/// What a click on the toolbar asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    /// Only the toolbar changed (expanded/collapsed): resize and redraw it.
    Relayout,
    /// Switch tool (`None` = no tool, clicks go through to the apps underneath).
    SetTool(Option<Tool>),
    ClearDrawing,
    /// Drawings fade out after a while (`true`) or stay until cleared (`false`).
    SetFade(bool),
    Stop,
}

/// The active tool. Only one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Draw,
    Move,
    Resize,
}

impl Tool {
    /// The region-editing mode for Move/Resize (`None` for Draw).
    pub fn edit_mode(self) -> Option<EditMode> {
        match self {
            Tool::Move => Some(EditMode::Move),
            Tool::Resize => Some(EditMode::Resize),
            Tool::Draw => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Toolbar {
    expanded: bool,
    tool: Option<Tool>,
    fade: bool,
}

impl Toolbar {
    /// Start with drawings fading (`true`) or fixed (`false`).
    pub fn with_fade(fade: bool) -> Self {
        Self {
            fade,
            ..Self::default()
        }
    }

    pub fn fade(&self) -> bool {
        self.fade
    }

    pub fn is_expanded(&self) -> bool {
        self.expanded
    }

    pub fn tool(&self) -> Option<Tool> {
        self.tool
    }

    /// Items left to right. The toggle stays at the right edge so it doesn't jump.
    pub fn items(&self) -> &'static [ToolbarItem] {
        if self.expanded {
            &[
                ToolbarItem::Draw,
                ToolbarItem::Fade,
                ToolbarItem::Clear,
                ToolbarItem::Move,
                ToolbarItem::Resize,
                ToolbarItem::Stop,
                ToolbarItem::Toggle,
            ]
        } else {
            &[ToolbarItem::Toggle]
        }
    }

    pub fn size(&self) -> Size {
        let n = self.items().len() as f64;
        Size::new(n * BUTTON + (n + 1.0) * PAD, BUTTON + 2.0 * PAD)
    }

    pub fn layout(&self) -> Vec<(ToolbarItem, Rect)> {
        self.items()
            .iter()
            .enumerate()
            .map(|(i, &item)| {
                let x = PAD + i as f64 * (BUTTON + PAD);
                (item, Rect::new(x, PAD, BUTTON, BUTTON))
            })
            .collect()
    }

    pub fn hit(&self, p: Point) -> Option<ToolbarItem> {
        self.layout()
            .into_iter()
            .find(|(_, r)| p.x >= r.x && p.x <= r.right() && p.y >= r.y && p.y <= r.bottom())
            .map(|(item, _)| item)
    }

    /// Whether `item` is drawn as selected.
    pub fn is_active(&self, item: ToolbarItem) -> bool {
        match item {
            ToolbarItem::Toggle => self.expanded,
            ToolbarItem::Draw => self.tool == Some(Tool::Draw),
            ToolbarItem::Fade => self.fade,
            ToolbarItem::Move => self.tool == Some(Tool::Move),
            ToolbarItem::Resize => self.tool == Some(Tool::Resize),
            ToolbarItem::Clear | ToolbarItem::Stop => false,
        }
    }

    pub fn click(&mut self, item: ToolbarItem) -> ToolbarAction {
        match item {
            ToolbarItem::Toggle => {
                self.expanded = !self.expanded;
                if !self.expanded && self.tool.is_some() {
                    // Collapsing also leaves the current tool.
                    self.tool = None;
                    return ToolbarAction::SetTool(None);
                }
                ToolbarAction::Relayout
            }
            ToolbarItem::Draw => self.toggle_tool(Tool::Draw),
            ToolbarItem::Clear => ToolbarAction::ClearDrawing,
            ToolbarItem::Fade => {
                self.fade = !self.fade;
                ToolbarAction::SetFade(self.fade)
            }
            ToolbarItem::Move => self.toggle_tool(Tool::Move),
            ToolbarItem::Resize => self.toggle_tool(Tool::Resize),
            ToolbarItem::Stop => ToolbarAction::Stop,
        }
    }

    /// Leave the current tool (Esc / Enter).
    pub fn clear_tool(&mut self) {
        self.tool = None;
    }

    fn toggle_tool(&mut self, tool: Tool) -> ToolbarAction {
        self.tool = if self.tool == Some(tool) {
            None
        } else {
            Some(tool)
        };
        ToolbarAction::SetTool(self.tool)
    }
}

/// Where the toolbar goes (display-local points): right-aligned just above the region,
/// else just below it, else inside its top-right corner. Always kept inside `screen`,
/// which should be the display's *usable* area (without menu bar / Dock).
pub fn toolbar_position(region: &Rect, screen: &Rect, size: Size, border: f64) -> Point {
    let x = (region.right() + border - size.width)
        .clamp(screen.x, (screen.right() - size.width).max(screen.x));
    let above = region.y - border - GAP - size.height;
    let below = region.bottom() + border + GAP;
    let y = if above >= screen.y {
        above
    } else if below + size.height <= screen.bottom() {
        below
    } else {
        // No room outside: inside the region's top-right corner, but never above the
        // usable area (e.g. under the menu bar, where it couldn't be clicked).
        region.y.max(screen.y) + GAP
    };
    Point::new(
        x,
        y.clamp(screen.y, (screen.bottom() - size.height).max(screen.y)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_and_collapses() {
        let mut t = Toolbar::default();
        assert_eq!(t.items(), &[ToolbarItem::Toggle]);
        assert_eq!(t.click(ToolbarItem::Toggle), ToolbarAction::Relayout);
        assert_eq!(t.items().len(), 7);
        assert!(t.size().width > BUTTON * 7.0);
    }

    #[test]
    fn hit_finds_items() {
        let mut t = Toolbar::default();
        t.click(ToolbarItem::Toggle);
        let p = |i: f64| Point::new(PAD + i * (BUTTON + PAD) + 10.0, PAD + 10.0);
        assert_eq!(t.hit(p(0.0)), Some(ToolbarItem::Draw));
        assert_eq!(t.hit(p(1.0)), Some(ToolbarItem::Fade));
        assert_eq!(t.hit(p(3.0)), Some(ToolbarItem::Move));
        assert_eq!(t.hit(p(6.0)), Some(ToolbarItem::Toggle));
        assert_eq!(t.hit(Point::new(1.0, 1.0)), None);
    }

    #[test]
    fn tools_toggle_and_collapse_clears() {
        let mut t = Toolbar::default();
        t.click(ToolbarItem::Toggle);
        assert_eq!(
            t.click(ToolbarItem::Move),
            ToolbarAction::SetTool(Some(Tool::Move))
        );
        assert_eq!(
            t.click(ToolbarItem::Draw),
            ToolbarAction::SetTool(Some(Tool::Draw))
        );
        assert_eq!(t.click(ToolbarItem::Clear), ToolbarAction::ClearDrawing);
        assert_eq!(t.click(ToolbarItem::Fade), ToolbarAction::SetFade(true));
        assert!(t.is_active(ToolbarItem::Fade));
        assert_eq!(t.click(ToolbarItem::Fade), ToolbarAction::SetFade(false));
        assert_eq!(t.tool(), Some(Tool::Draw)); // clearing keeps the tool
        assert_eq!(
            t.click(ToolbarItem::Resize),
            ToolbarAction::SetTool(Some(Tool::Resize))
        );
        assert_eq!(t.click(ToolbarItem::Resize), ToolbarAction::SetTool(None));
        t.click(ToolbarItem::Move);
        assert_eq!(t.click(ToolbarItem::Toggle), ToolbarAction::SetTool(None));
        assert_eq!(t.tool(), None);
    }

    #[test]
    fn full_screen_region_stays_in_usable_area() {
        // Region covers the whole display; usable area starts below a 33pt menu bar.
        let usable = Rect::new(0.0, 33.0, 1000.0, 700.0);
        let size = Size::new(150.0, 40.0);
        let p = toolbar_position(&Rect::new(0.0, 0.0, 1000.0, 800.0), &usable, size, 3.0);
        assert!(p.y >= 33.0);
        assert!(p.y + size.height <= usable.bottom());
        assert!(p.x + size.width <= usable.right());
    }

    #[test]
    fn position_prefers_above_then_below() {
        let screen = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let size = Size::new(150.0, 40.0);
        let p = toolbar_position(&Rect::new(100.0, 300.0, 400.0, 200.0), &screen, size, 3.0);
        assert!(p.y + size.height <= 300.0);
        assert_eq!(p.x + size.width, 503.0);
        let p = toolbar_position(&Rect::new(100.0, 10.0, 400.0, 200.0), &screen, size, 3.0);
        assert!(p.y >= 210.0);
    }
}
