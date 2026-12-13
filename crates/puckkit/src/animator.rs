//! Animator: the manifest-driven state machine that picks the clip, frame, and speech bubble.

use std::mem;

use puck_client::{Tone, states};

use crate::pack::Pack;

/// Seconds a non-sticky bubble stays visible before it fades.
const BUBBLE_FADE_SECS: u64 = 5;

/// A speech bubble next to the pet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bubble {
    /// Bold headline of the bubble.
    pub title: String,
    /// Secondary line below the headline.
    pub detail: String,
    /// Visual tone of the bubble.
    pub tone: Tone,
    /// Whether the bubble stays visible until it is clicked, poked, or replaced.
    pub sticky: bool,
    /// URL that a click on the bubble opens.
    pub click_url: Option<String>,
}

/// Everything the shell needs to draw one frame of the pet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderSnapshot {
    /// Name of the clip on screen.
    pub clip: String,
    /// Index of the frame inside the clip.
    pub frame: usize,
    /// Bubble to show, or `None` when it is hidden.
    pub bubble: Option<Bubble>,
}

/// Turns host states, events, and pokes into the clip, frame, and bubble to draw on each tick.
#[derive(Debug)]
pub struct Animator {
    /// Pack whose manifest decides every clip and timing.
    pack: Pack,
    /// Continuous state the host set last.
    base_state: String,
    /// Transient reaction that covers the base state while it holds.
    event: Option<ActiveEvent>,
    /// Clip on screen and how far it has played.
    playback: Playback,
    /// Latest bubble with text, kept so hover and poke can show it again.
    last_bubble: Option<Bubble>,
    /// Title and detail of the latest message that had text, for the status line.
    status: (String, String),
    /// Ticks left before a non-sticky bubble hides.
    bubble_fade_ticks: u64,
    /// Whether the pointer is over the pet.
    hovered: bool,
    /// Ticks the pet has been idle without anything else happening.
    idle_ticks: u64,
    /// Idle loops played since the last quirk.
    idle_loops: u32,
}

/// A transient reaction that covers the base state.
#[derive(Debug)]
struct ActiveEvent {
    /// State the event plays.
    state: String,
    /// Ticks left before the event ends, or `None` when it holds until the base state changes.
    remaining_ticks: Option<u64>,
}

/// The clip on screen, its frame, and how it ends.
#[derive(Debug)]
struct Playback {
    /// Name of the clip.
    clip: String,
    /// Index of the frame on screen.
    frame: usize,
    /// Whether the clip plays once and then gives way to the loop of the current state.
    once: bool,
    /// Whether the next tick shows the first frame instead of moving past it.
    fresh: bool,
}

impl Animator {
    /// Creates an animator for `pack` that starts asleep when the pack has a sleep clip.
    pub fn new(pack: Pack) -> Self {
        let base_state = resting_state(&pack).to_owned();
        let playback = Playback::new(pack.resolve_clip(&base_state).to_owned(), false);
        Self {
            pack,
            base_state,
            event: None,
            playback,
            last_bubble: None,
            status: (String::new(), String::new()),
            bubble_fade_ticks: 0,
            hovered: false,
            idle_ticks: 0,
            idle_loops: 0,
        }
    }

    /// Returns the pack in use.
    pub fn pack(&self) -> &Pack {
        &self.pack
    }

    /// Replaces the pack, resolves the current state again, and restarts at frame 0.
    pub fn set_pack(&mut self, pack: Pack) {
        let old_fps = self.pack.fps();
        self.pack = pack;
        self.rescale_timers(old_fps);
        self.wake_without_sleep_clip();
        self.restart_idle();
        self.playback = Playback::new(self.target_clip(), false);
    }

    /// Sets the continuous state, which may end the running event and replaces the bubble.
    pub fn apply_state(
        &mut self,
        state: String,
        title: String,
        detail: String,
        tone: Tone,
        click_url: Option<String>,
    ) {
        let from = self.effective_state().to_owned();
        let base_changed = self.base_state != state;
        let active_change = base_changed && is_active(&state);
        self.base_state = state;
        self.preempt_event(base_changed, active_change);
        if active_change {
            self.unstick_bubble();
        }
        let bubble = Bubble {
            title,
            detail,
            tone,
            sticky: false,
            click_url,
        };
        self.show_state_bubble(bubble);
        self.switch_from(&from);
    }

    /// Starts a transient reaction that holds for `hold_secs`, or until the state changes when 0.
    // The arguments mirror the fields of the wire message.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_event(
        &mut self,
        state: String,
        title: String,
        detail: String,
        tone: Tone,
        hold_secs: u64,
        sticky_bubble: bool,
        click_url: Option<String>,
    ) {
        let from = self.effective_state().to_owned();
        let remaining_ticks = (hold_secs > 0).then(|| self.ticks_for(hold_secs));
        self.event = Some(ActiveEvent {
            state,
            remaining_ticks,
        });
        let bubble = Bubble {
            title,
            detail,
            tone,
            sticky: sticky_bubble,
            click_url,
        };
        self.show_event_bubble(bubble);
        self.switch_from(&from);
    }

    /// Reacts to a click on the pet: wakes it, shows the latest bubble, and plays the petted clip.
    pub fn poke(&mut self) {
        let from = self.effective_state().to_owned();
        self.wake();
        self.reveal_bubble();
        self.switch_from(&from);
        self.restart_idle();
        self.play_petted();
    }

    /// Hides the bubble until the pointer enters the pet again.
    pub fn dismiss_bubble(&mut self) {
        self.unstick_bubble();
        self.bubble_fade_ticks = 0;
        self.hovered = false;
    }

    /// Records whether the pointer is over the pet, which keeps the latest bubble visible.
    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    /// Advances the animation by one frame and returns what to draw.
    pub fn tick(&mut self) -> RenderSnapshot {
        self.fade_bubble();
        self.hold_event();
        self.count_idle();
        self.advance_playback();
        self.current()
    }

    /// Returns what to draw without advancing the animation.
    pub fn current(&self) -> RenderSnapshot {
        RenderSnapshot {
            clip: self.playback.clip.clone(),
            frame: self.playback.frame,
            bubble: self.visible_bubble().cloned(),
        }
    }

    /// Returns the title and detail of the latest message that had text.
    pub fn summary(&self) -> (&str, &str) {
        (&self.status.0, &self.status.1)
    }

    /// Returns the click URL of the bubble on screen.
    pub fn active_click_url(&self) -> Option<&str> {
        self.visible_bubble()?.click_url.as_deref()
    }

    /// Returns the state on screen: the running event's, or else the base state.
    fn effective_state(&self) -> &str {
        match &self.event {
            Some(event) => &event.state,
            None => &self.base_state,
        }
    }

    /// Returns the clip that the effective state resolves to in the current pack.
    fn target_clip(&self) -> String {
        self.pack.resolve_clip(self.effective_state()).to_owned()
    }

    /// Converts seconds to ticks at the frame rate of the current pack.
    fn ticks_for(&self, secs: u64) -> u64 {
        secs.saturating_mul(u64::from(self.pack.fps()))
    }

    /// Returns the bubble that is visible right now, if any.
    fn visible_bubble(&self) -> Option<&Bubble> {
        let bubble = self.last_bubble.as_ref()?;
        let visible = bubble.sticky || self.bubble_fade_ticks > 0 || self.hovered;
        visible.then_some(bubble)
    }

    /// Ends the running event when the new base state is entitled to preempt it.
    fn preempt_event(&mut self, base_changed: bool, active_change: bool) {
        let Some(event) = &self.event else {
            return;
        };
        let preempted = match event.remaining_ticks {
            Some(_) => active_change,
            None => base_changed,
        };
        if preempted {
            self.event = None;
        }
    }

    /// Shows the bubble of a state message unless a sticky bubble holds the spot.
    fn show_state_bubble(&mut self, bubble: Bubble) {
        if bubble.is_silent() {
            return;
        }
        self.status = (bubble.title.clone(), bubble.detail.clone());
        if self.is_bubble_sticky() {
            return;
        }
        self.show_bubble(bubble);
    }

    /// Shows the bubble of an event message, which always replaces a sticky bubble.
    fn show_event_bubble(&mut self, bubble: Bubble) {
        self.unstick_bubble();
        if bubble.is_silent() {
            return;
        }
        self.status = (bubble.title.clone(), bubble.detail.clone());
        self.show_bubble(bubble);
    }

    /// Makes `bubble` the one to show and starts its fade unless it is sticky.
    fn show_bubble(&mut self, bubble: Bubble) {
        self.bubble_fade_ticks = if bubble.sticky {
            0
        } else {
            self.ticks_for(BUBBLE_FADE_SECS)
        };
        self.last_bubble = Some(bubble);
    }

    /// Tells whether the latest bubble stays until it is clicked, poked, or replaced.
    fn is_bubble_sticky(&self) -> bool {
        self.last_bubble
            .as_ref()
            .is_some_and(|bubble| bubble.sticky)
    }

    /// Lets the latest bubble end by fading instead of staying, without touching its text.
    fn unstick_bubble(&mut self) {
        if let Some(bubble) = &mut self.last_bubble {
            bubble.sticky = false;
        }
    }

    /// Shows the latest bubble again for a full fade period and ends its stickiness.
    fn reveal_bubble(&mut self) {
        if self.last_bubble.is_none() {
            return;
        }
        self.unstick_bubble();
        self.bubble_fade_ticks = self.ticks_for(BUBBLE_FADE_SECS);
    }

    /// Changes a sleeping pet to idle.
    fn wake(&mut self) {
        if self.base_state == states::SLEEP {
            self.base_state = states::IDLE.to_owned();
        }
    }

    /// Plays the petted clip once, when the pack has one.
    fn play_petted(&mut self) {
        let Some(clip) = self.pack.manifest().petted_clip.clone() else {
            return;
        };
        self.playback = Playback::new(clip, true);
    }

    /// Starts the clip for the new effective state, through a bridge clip when the pack has one.
    fn switch_from(&mut self, from_state: &str) {
        let to_state = self.effective_state().to_owned();
        if from_state == to_state {
            return;
        }
        self.restart_idle();
        let to_clip = self.pack.resolve_clip(&to_state).to_owned();
        if self.pack.resolve_clip(from_state) == to_clip {
            return;
        }
        self.playback = match self.pack.transition_for(from_state, &to_state) {
            Some(bridge) => Playback::new(bridge.to_owned(), true),
            None => Playback::new(to_clip, false),
        };
    }

    /// Restarts the countdown to sleep and the count of idle loops.
    fn restart_idle(&mut self) {
        self.idle_ticks = 0;
        self.idle_loops = 0;
    }

    /// Counts down the fade of a non-sticky bubble.
    fn fade_bubble(&mut self) {
        self.bubble_fade_ticks = self.bubble_fade_ticks.saturating_sub(1);
    }

    /// Counts down the running event and returns to the base state when it ends.
    fn hold_event(&mut self) {
        let Some(event) = &mut self.event else {
            return;
        };
        let Some(remaining) = &mut event.remaining_ticks else {
            return;
        };
        *remaining = remaining.saturating_sub(1);
        if *remaining == 0 {
            self.end_event();
        }
    }

    /// Drops the running event, plays the way back to the base state, and restarts the idle count.
    fn end_event(&mut self) {
        let from = self.effective_state().to_owned();
        self.event = None;
        self.switch_from(&from);
        self.restart_idle();
    }

    /// Counts idle time while no event runs and sleeps the pet once the idle seconds pass.
    fn count_idle(&mut self) {
        if self.event.is_some() || self.base_state != states::IDLE {
            return;
        }
        self.idle_ticks = self.idle_ticks.saturating_add(1);
        if self.is_sleepy() {
            self.fall_asleep();
        }
    }

    /// Tells whether the pack lets the pet sleep and it has been idle long enough.
    fn is_sleepy(&self) -> bool {
        let idle_sleep_secs = self.pack.manifest().idle_sleep_secs;
        idle_sleep_secs > 0
            && self.pack.has_distinct_clip(states::SLEEP)
            && self.idle_ticks >= self.ticks_for(idle_sleep_secs)
    }

    /// Changes the base state to sleep and plays the way there.
    fn fall_asleep(&mut self) {
        self.base_state = states::SLEEP.to_owned();
        self.switch_from(states::IDLE);
    }

    /// Moves to the next frame, and handles the end of the clip.
    fn advance_playback(&mut self) {
        if mem::take(&mut self.playback.fresh) {
            return;
        }
        let (frames, looping) = self.playing_clip_shape();
        let next_frame = self.playback.frame + 1;
        if next_frame < frames {
            self.playback.frame = next_frame;
        } else if self.playback.once {
            self.settle();
        } else if looping {
            self.complete_loop();
        }
    }

    /// Returns the frame count and looping flag of the clip on screen.
    fn playing_clip_shape(&self) -> (usize, bool) {
        let meta = self.pack.clip(&self.playback.clip);
        meta.map_or((1, false), |meta| (meta.count, meta.looping))
    }

    /// Ends a one-shot clip by looping the clip of the effective state.
    fn settle(&mut self) {
        self.playback = Playback::new(self.target_clip(), false).shown();
    }

    /// Wraps a looping clip to its first frame and plays the quirk when it is due.
    fn complete_loop(&mut self) {
        self.playback.frame = 0;
        if self.effective_state() != states::IDLE {
            return;
        }
        self.idle_loops = self.idle_loops.saturating_add(1);
        self.play_quirk_if_due();
    }

    /// Plays the quirk clip once when enough idle loops have passed.
    fn play_quirk_if_due(&mut self) {
        let manifest = self.pack.manifest();
        let Some(quirk) = &manifest.quirk_clip else {
            return;
        };
        if self.idle_loops < manifest.quirk_after_loops {
            return;
        }
        self.playback = Playback::new(quirk.clone(), true).shown();
        self.idle_loops = 0;
    }

    /// Converts the remaining event and fade ticks from the old frame rate to the new one.
    fn rescale_timers(&mut self, old_fps: u8) {
        let new_fps = self.pack.fps();
        if let Some(event) = &mut self.event {
            let rescaled = event
                .remaining_ticks
                .map(|ticks| rescale_ticks(ticks, old_fps, new_fps));
            event.remaining_ticks = rescaled;
        }
        self.bubble_fade_ticks = rescale_ticks(self.bubble_fade_ticks, old_fps, new_fps);
    }

    /// Changes a sleeping pet to idle when the new pack has no sleep clip to show.
    fn wake_without_sleep_clip(&mut self) {
        if !self.pack.has_distinct_clip(states::SLEEP) {
            self.wake();
        }
    }
}

impl Bubble {
    /// Tells whether the bubble has no text to show.
    fn is_silent(&self) -> bool {
        self.title.is_empty() && self.detail.is_empty()
    }
}

impl Playback {
    /// Starts `clip`, whose first frame the next tick shows.
    fn new(clip: String, once: bool) -> Self {
        Self {
            clip,
            frame: 0,
            once,
            fresh: true,
        }
    }

    /// Counts the first frame as shown already, for a clip that starts during a tick.
    fn shown(self) -> Self {
        Self {
            fresh: false,
            ..self
        }
    }
}

/// Returns the state a new animator starts in: sleep when the pack has a sleep clip, else idle.
fn resting_state(pack: &Pack) -> &'static str {
    if pack.has_distinct_clip(states::SLEEP) {
        states::SLEEP
    } else {
        states::IDLE
    }
}

/// Tells whether `state` is neither sleep nor idle.
fn is_active(state: &str) -> bool {
    state != states::IDLE && state != states::SLEEP
}

/// Converts a tick count between frame rates, rounding up so that a pending tick is not lost.
fn rescale_ticks(ticks: u64, from_fps: u8, to_fps: u8) -> u64 {
    ticks
        .saturating_mul(u64::from(to_fps))
        .div_ceil(u64::from(from_fps))
}
