//! The app's flow as plain state: starting → loading → selecting → sharing, and how it ends.
//! The app reports what happens as [`FlowInput`]s and carries out the [`FlowEffect`]s.

use crate::capture::CaptureError;
use crate::geometry::Rect;

/// Why the app is exiting with an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    /// Screen recording permission is missing (the fix is in System Settings).
    pub permission: bool,
}

/// What to tell the user about a [`Failure`] once the windows are gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitReport {
    /// The OS is showing its own permission prompt: a second dialog would say the same.
    SystemPrompt,
    PermissionDialog,
    ErrorDialog(String),
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            permission: false,
        }
    }

    /// `first_permission_request`: the OS has just been asked for the permission for the
    /// first time, which is the only time it shows its prompt.
    pub fn report(&self, first_permission_request: bool) -> ExitReport {
        match (self.permission, first_permission_request) {
            (true, true) => ExitReport::SystemPrompt,
            (true, false) => ExitReport::PermissionDialog,
            (false, _) => ExitReport::ErrorDialog(self.message.clone()),
        }
    }
}

impl From<&CaptureError> for Failure {
    fn from(e: &CaptureError) -> Self {
        Self {
            message: e.to_string(),
            permission: matches!(e, CaptureError::PermissionDenied(_)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    /// Waiting for the screenshot behind the selection.
    Loading,
    Selecting,
    Sharing,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlowInput {
    Started,
    ScreenshotReady,
    RegionConfirmed(Rect),
    SelectionCancelled,
    /// While sharing: the user finished moving or resizing the region.
    RegionMoved(Rect),
    /// While sharing: pick another region.
    Reselect,
    Quit,
    Failed(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlowEffect {
    /// Close every window and take a screenshot for the selection.
    TakeScreenshot,
    /// Show the selection over the screenshot, starting from `initial` if there is one.
    OpenSelection {
        initial: Option<Rect>,
    },
    StartSharing(Rect),
    /// Save the region so the next run starts from it.
    RememberRegion(Rect),
    Exit,
}

pub struct Flow {
    phase: Phase,
    /// Last shared region, offered again in the next selection.
    last_region: Option<Rect>,
    failure: Option<Failure>,
}

impl Default for Flow {
    fn default() -> Self {
        Self {
            phase: Phase::Starting,
            last_region: None,
            failure: None,
        }
    }
}

impl Flow {
    /// `last_region`: the region remembered from a previous run, if any.
    pub fn new(last_region: Option<Rect>) -> Self {
        Self {
            last_region,
            ..Self::default()
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The error that made the app exit, if any.
    pub fn take_failure(&mut self) -> Option<Failure> {
        self.failure.take()
    }

    /// Inputs that don't belong to the current phase are ignored: they are late arrivals,
    /// like a screenshot that finishes after the user has already quit.
    pub fn handle(&mut self, input: FlowInput) -> Vec<FlowEffect> {
        match (self.phase, input) {
            (Phase::Starting, FlowInput::Started) | (Phase::Sharing, FlowInput::Reselect) => {
                self.phase = Phase::Loading;
                vec![FlowEffect::TakeScreenshot]
            }
            (Phase::Loading, FlowInput::ScreenshotReady) => {
                self.phase = Phase::Selecting;
                vec![FlowEffect::OpenSelection {
                    initial: self.last_region,
                }]
            }
            (Phase::Selecting, FlowInput::RegionConfirmed(region)) => {
                self.phase = Phase::Sharing;
                let mut effects = self.remember(region);
                effects.push(FlowEffect::StartSharing(region));
                effects
            }
            (Phase::Sharing, FlowInput::RegionMoved(region)) => self.remember(region),
            (Phase::Selecting, FlowInput::SelectionCancelled) | (_, FlowInput::Quit) => {
                vec![FlowEffect::Exit]
            }
            (_, FlowInput::Failed(failure)) => {
                // Keep the first error: later ones are usually its consequences.
                self.failure.get_or_insert(failure);
                vec![FlowEffect::Exit]
            }
            _ => Vec::new(),
        }
    }

    fn remember(&mut self, region: Rect) -> Vec<FlowEffect> {
        if self.last_region == Some(region) {
            return Vec::new();
        }
        self.last_region = Some(region);
        vec![FlowEffect::RememberRegion(region)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION: Rect = Rect::new(10.0, 20.0, 300.0, 200.0);

    /// A flow that has reached the selection.
    fn selecting() -> Flow {
        let mut flow = Flow::default();
        flow.handle(FlowInput::Started);
        flow.handle(FlowInput::ScreenshotReady);
        flow
    }

    #[test]
    fn starts_by_taking_a_screenshot_once() {
        let mut flow = Flow::default();
        assert_eq!(
            flow.handle(FlowInput::Started),
            [FlowEffect::TakeScreenshot]
        );
        assert_eq!(flow.phase(), Phase::Loading);
        // The OS can report "started" again (e.g. when the app is resumed).
        assert_eq!(flow.handle(FlowInput::Started), []);
    }

    #[test]
    fn the_first_selection_has_no_previous_region() {
        let mut flow = Flow::default();
        flow.handle(FlowInput::Started);
        assert_eq!(
            flow.handle(FlowInput::ScreenshotReady),
            [FlowEffect::OpenSelection { initial: None }]
        );
        assert_eq!(flow.phase(), Phase::Selecting);
    }

    #[test]
    fn confirming_a_region_remembers_it_and_starts_sharing() {
        let mut flow = selecting();
        assert_eq!(
            flow.handle(FlowInput::RegionConfirmed(REGION)),
            [
                FlowEffect::RememberRegion(REGION),
                FlowEffect::StartSharing(REGION),
            ]
        );
        assert_eq!(flow.phase(), Phase::Sharing);
    }

    #[test]
    fn a_region_from_a_previous_run_is_offered_first() {
        let mut flow = Flow::new(Some(REGION));
        flow.handle(FlowInput::Started);
        assert_eq!(
            flow.handle(FlowInput::ScreenshotReady),
            [FlowEffect::OpenSelection {
                initial: Some(REGION)
            }]
        );
        // Confirming it unchanged: nothing new to save.
        assert_eq!(
            flow.handle(FlowInput::RegionConfirmed(REGION)),
            [FlowEffect::StartSharing(REGION)]
        );
    }

    #[test]
    fn moving_the_region_while_sharing_is_what_gets_remembered() {
        let moved = Rect::new(50.0, 60.0, 300.0, 200.0);
        let mut flow = selecting();
        flow.handle(FlowInput::RegionConfirmed(REGION));
        assert_eq!(
            flow.handle(FlowInput::RegionMoved(moved)),
            [FlowEffect::RememberRegion(moved)]
        );
        // Releasing the mouse without moving it is not a change.
        assert_eq!(flow.handle(FlowInput::RegionMoved(moved)), []);

        flow.handle(FlowInput::Reselect);
        assert_eq!(
            flow.handle(FlowInput::ScreenshotReady),
            [FlowEffect::OpenSelection {
                initial: Some(moved)
            }]
        );
    }

    #[test]
    fn a_region_can_only_move_while_sharing() {
        let mut flow = selecting();
        assert_eq!(flow.handle(FlowInput::RegionMoved(REGION)), []);
    }

    #[test]
    fn reselecting_offers_the_last_region_again() {
        let mut flow = selecting();
        flow.handle(FlowInput::RegionConfirmed(REGION));
        assert_eq!(
            flow.handle(FlowInput::Reselect),
            [FlowEffect::TakeScreenshot]
        );
        assert_eq!(
            flow.handle(FlowInput::ScreenshotReady),
            [FlowEffect::OpenSelection {
                initial: Some(REGION)
            }]
        );
    }

    #[test]
    fn cancelling_the_selection_or_quitting_exits_without_an_error() {
        let mut flow = selecting();
        assert_eq!(
            flow.handle(FlowInput::SelectionCancelled),
            [FlowEffect::Exit]
        );
        assert_eq!(flow.take_failure(), None);

        let mut flow = selecting();
        flow.handle(FlowInput::RegionConfirmed(REGION));
        assert_eq!(flow.handle(FlowInput::Quit), [FlowEffect::Exit]);
        assert_eq!(flow.take_failure(), None);
    }

    #[test]
    fn late_inputs_are_ignored() {
        let mut flow = selecting();
        // A second screenshot arriving while already selecting.
        assert_eq!(flow.handle(FlowInput::ScreenshotReady), []);
        assert_eq!(flow.handle(FlowInput::Reselect), []);
        flow.handle(FlowInput::RegionConfirmed(REGION));
        assert_eq!(flow.handle(FlowInput::RegionConfirmed(REGION)), []);
        assert_eq!(flow.handle(FlowInput::SelectionCancelled), []);
        assert_eq!(flow.phase(), Phase::Sharing);
    }

    #[test]
    fn a_failure_exits_and_the_first_one_is_kept() {
        let mut flow = Flow::default();
        flow.handle(FlowInput::Started);
        let first = Failure::from(&CaptureError::PermissionDenied("declined".into()));
        assert_eq!(
            flow.handle(FlowInput::Failed(first.clone())),
            [FlowEffect::Exit]
        );
        flow.handle(FlowInput::Failed(Failure::new("something after")));
        assert_eq!(flow.take_failure(), Some(first));
    }

    #[test]
    fn only_a_permission_error_counts_as_permission() {
        assert!(Failure::from(&CaptureError::PermissionDenied("x".into())).permission);
        assert!(!Failure::from(&CaptureError::Backend("x".into())).permission);
        assert!(!Failure::from(&CaptureError::DisplayNotFound(1)).permission);
        assert!(!Failure::new("no window").permission);
    }

    #[test]
    fn missing_permission_shows_one_prompt_at_a_time() {
        let failure = Failure::from(&CaptureError::PermissionDenied("declined".into()));
        // The first time the OS prompts; ours would be a second window saying the same.
        assert_eq!(failure.report(true), ExitReport::SystemPrompt);
        // Afterwards the OS stays silent, so Mirilla has to explain.
        assert_eq!(failure.report(false), ExitReport::PermissionDialog);
    }

    #[test]
    fn other_errors_are_always_shown() {
        let failure = Failure::new("could not create windows");
        let expected = ExitReport::ErrorDialog("could not create windows".into());
        assert_eq!(failure.report(false), expected);
        assert_eq!(failure.report(true), expected);
    }
}
