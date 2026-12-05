//! Meteor lanes, a sicompass game you can play by ear.
//!
//! Meteors fall down three lanes towards the ship at the bottom. Left and Right
//! change lane. Holding Space charges the shield, and letting go fires it up the
//! lane, which breaks the first meteor in it. Every meteor is heard in its lane,
//! panned left, middle or right, two seconds before it arrives, so the game is
//! played as well with the eyes shut as open. A meteor that passes scores a point
//! and one shot down scores two. Three hits and the game is over.
//!
//! [`Game`] is the game, a pure function of the controls and the time, stepped
//! in fixed ticks and tested here. [`Arcade`] is the plugin: it turns the app's
//! canvas input (`sicompass_sdk::canvas`) into controls, and what happened into
//! drawing, sounds and words. `src/main.rs` makes it the program.

use sicompass_sdk::canvas::{
    self, CanvasEvent, CanvasFrame, CanvasInput, CanvasOp, CanvasSize, CanvasSpec, Sound, SoundOp,
    SoundSource, Sprite, SpriteSource, TextAlign,
};
use sicompass_sdk::plugin::{
    DashboardKind, Descriptor, FfonElement, Frame, Plugin, PollResult, host,
};
use sicompass_sdk::{DashboardKeysym, DashboardPalette};

/// The plugin's name, as in `plugin.json`, which is also its `asset:` namespace.
const NAME: &str = "arcade";

/// The canvas, in units. The app scales it to the window and keeps its shape.
pub const WIDTH: f32 = 320.0;
pub const HEIGHT: f32 = 180.0;
pub const LANES: usize = 3;

/// Where the ship is, and how big it and the meteors are drawn.
pub const SHIP_Y: f32 = 160.0;
const SHIP_SIZE: f32 = 20.0;
const METEOR_SIZE: f32 = 18.0;
/// A meteor reaches the ship when it is this close above it.
const REACH: f32 = (SHIP_SIZE + METEOR_SIZE) / 2.0 * 0.8;
/// Where a meteor starts, just above the canvas.
const START_Y: f32 = -METEOR_SIZE;

/// The game moves in steps of this many milliseconds, whatever the frame rate.
pub const TICK_MS: u32 = 10;
/// At most this much time is caught up at once, so a stall is not a jump.
const MAX_CATCH_UP_MS: u32 = 250;
/// How long Space is held for a full shield.
pub const CHARGE_MS: u32 = 600;
/// How long before a meteor arrives it is heard.
pub const WARN_MS: u32 = 2000;
pub const LIVES: u32 = 3;
/// How long the shot is drawn.
const SHOT_SHOWN_MS: u32 = 120;

/// The sprites and sounds, by id.
const SHIP: u16 = 1;
const METEOR: u16 = 2;
const WHOOSH: u16 = 1;
const SHOT: u16 = 2;
const HIT: u16 = 3;
const CHARGED: u16 = 4;
const POINT: u16 = 5;

/// The voices: one for each lane's whoosh, so a meteor shot down silences its own.
const SHOT_VOICE: u8 = 0;
const fn lane_voice(lane: usize) -> u8 {
    1 + lane as u8
}
const HIT_VOICE: u8 = 4;
const CHARGE_VOICE: u8 = 5;
const POINT_VOICE: u8 = 6;

/// The middle of `lane`.
pub fn lane_x(lane: usize) -> f32 {
    WIDTH * (lane as f32 + 0.5) / LANES as f32
}

/// Where `lane` is heard: left, middle or right.
pub fn lane_pan(lane: usize) -> f32 {
    [-0.9, 0.0, 0.9][lane.min(LANES - 1)]
}

/// How fast meteors fall at `score`, in units a second.
pub fn speed(score: u32) -> f32 {
    (45.0 + 2.5 * score as f32).min(150.0)
}

/// How long between two meteors at `score`.
pub fn spawn_every_ms(score: u32) -> u32 {
    1500u32.saturating_sub(40 * score).max(650)
}

/// What the player does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Left,
    Right,
    /// Space went down.
    Charge,
    /// Space came up.
    Fire,
    Pause,
    Restart,
}

/// What happened, for the sounds and the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happening {
    Moved {
        lane: usize,
    },
    /// A meteor is two seconds from the ship's line, in `lane`.
    Warned {
        lane: usize,
    },
    Hit {
        lane: usize,
    },
    Passed {
        lane: usize,
    },
    Destroyed {
        lane: usize,
    },
    /// Fired before the shield was full: nothing happens.
    Fizzled,
    Charged,
    /// The score reached a multiple of five.
    Milestone {
        score: u32,
    },
    Paused,
    Resumed,
    GameOver {
        score: u32,
    },
    Restarted,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meteor {
    pub lane: usize,
    pub y: f32,
    /// Its turn, so each rock spins its own way.
    pub spin: f32,
    warned: bool,
    passed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub lane: usize,
    pub meteors: Vec<Meteor>,
    pub score: u32,
    pub lives: u32,
    pub paused: bool,
    pub over: bool,
    /// How long Space has been held, up to [`CHARGE_MS`].
    pub charge_ms: u32,
    charging: bool,
    /// Until the next meteor.
    spawn_in_ms: u32,
    /// Time not yet stepped, less than a tick.
    pending_ms: u32,
    /// Game time, which stands still while paused.
    pub time_ms: u64,
    /// How long ago the shield was fired, while it is drawn.
    pub shot_ms: Option<u32>,
    rng: u32,
}

impl Game {
    pub fn new(seed: u32) -> Game {
        Game {
            lane: 1,
            meteors: Vec::new(),
            score: 0,
            lives: LIVES,
            paused: false,
            over: false,
            charge_ms: 0,
            charging: false,
            spawn_in_ms: 800,
            pending_ms: 0,
            time_ms: 0,
            shot_ms: None,
            rng: seed.max(1),
        }
    }

    /// xorshift32: the same game for the same seed, which the tests rely on.
    fn random(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    /// Whether time moves.
    pub fn running(&self) -> bool {
        !self.paused && !self.over
    }

    pub fn control(&mut self, control: Control) -> Vec<Happening> {
        let mut out = Vec::new();
        match control {
            Control::Restart if self.over => {
                *self = Game::new(self.rng);
                out.push(Happening::Restarted);
            }
            Control::Pause if !self.over => {
                self.paused = !self.paused;
                self.charging = false;
                self.charge_ms = 0;
                out.push(if self.paused {
                    Happening::Paused
                } else {
                    Happening::Resumed
                });
            }
            _ if !self.running() => {}
            Control::Left if self.lane > 0 => {
                self.lane -= 1;
                out.push(Happening::Moved { lane: self.lane });
            }
            Control::Right if self.lane < LANES - 1 => {
                self.lane += 1;
                out.push(Happening::Moved { lane: self.lane });
            }
            Control::Charge => self.charging = true,
            Control::Fire => {
                let full = self.charge_ms >= CHARGE_MS;
                self.charging = false;
                self.charge_ms = 0;
                if !full {
                    out.push(Happening::Fizzled);
                } else {
                    self.shot_ms = Some(0);
                    // The first meteor up the lane: the lowest one not yet past.
                    let target = self
                        .meteors
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.lane == self.lane && !m.passed && m.y > 0.0)
                        .max_by(|a, b| a.1.y.total_cmp(&b.1.y))
                        .map(|(i, _)| i);
                    if let Some(i) = target {
                        let lane = self.meteors.remove(i).lane;
                        out.push(Happening::Destroyed { lane });
                        self.add_points(2, &mut out);
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// Let `ms` go by, in fixed ticks.
    pub fn advance(&mut self, ms: u32) -> Vec<Happening> {
        let mut out = Vec::new();
        if !self.running() {
            return out;
        }
        self.pending_ms += ms.min(MAX_CATCH_UP_MS);
        while self.pending_ms >= TICK_MS && self.running() {
            self.pending_ms -= TICK_MS;
            self.tick(&mut out);
        }
        out
    }

    fn tick(&mut self, out: &mut Vec<Happening>) {
        self.time_ms += u64::from(TICK_MS);
        self.shot_ms = self
            .shot_ms
            .map(|ms| ms + TICK_MS)
            .filter(|ms| *ms < SHOT_SHOWN_MS);
        if self.charging && self.charge_ms < CHARGE_MS {
            self.charge_ms = (self.charge_ms + TICK_MS).min(CHARGE_MS);
            if self.charge_ms == CHARGE_MS {
                out.push(Happening::Charged);
            }
        }

        self.spawn_in_ms = self.spawn_in_ms.saturating_sub(TICK_MS);
        if self.spawn_in_ms == 0 {
            let lane = self.random() as usize % LANES;
            let spin = (self.random() % 1000) as f32 / 1000.0;
            self.meteors.push(Meteor {
                lane,
                y: START_Y,
                spin,
                warned: false,
                passed: false,
            });
            self.spawn_in_ms = spawn_every_ms(self.score);
        }

        let step = speed(self.score) * TICK_MS as f32 / 1000.0;
        let warn_at = SHIP_Y - REACH - speed(self.score) * WARN_MS as f32 / 1000.0;
        let mut hit = None;
        let mut passed = 0;
        for m in &mut self.meteors {
            m.y += step;
            if !m.warned && m.y >= warn_at {
                m.warned = true;
                out.push(Happening::Warned { lane: m.lane });
            }
            if !m.passed && m.y >= SHIP_Y - REACH {
                m.passed = true;
                if m.lane == self.lane && hit.is_none() {
                    hit = Some(m.lane);
                } else {
                    passed += 1;
                    out.push(Happening::Passed { lane: m.lane });
                }
            }
        }
        if let Some(lane) = hit {
            // The meteor that hit is gone.
            if let Some(i) = self
                .meteors
                .iter()
                .position(|m| m.lane == lane && m.passed && m.y >= SHIP_Y - REACH && m.y < SHIP_Y)
            {
                self.meteors.remove(i);
            }
            self.lives = self.lives.saturating_sub(1);
            out.push(Happening::Hit { lane });
        }
        self.meteors.retain(|m| m.y < HEIGHT + METEOR_SIZE);
        if passed > 0 {
            self.add_points(passed, out);
        }
        if self.lives == 0 {
            self.over = true;
            self.charging = false;
            self.charge_ms = 0;
            out.push(Happening::GameOver { score: self.score });
        }
    }

    fn add_points(&mut self, points: u32, out: &mut Vec<Happening>) {
        let before = self.score;
        self.score += points;
        if self.score / 5 > before / 5 {
            out.push(Happening::Milestone {
                score: self.score / 5 * 5,
            });
        }
    }
}

/// The lane's name, in the user's language.
fn lane_name(lane: usize) -> String {
    host::translate(match lane {
        0 => "arcade-lane-left",
        1 => "arcade-lane-middle",
        _ => "arcade-lane-right",
    })
}

fn args(game: &Game) -> Vec<(String, String)> {
    vec![
        ("lane".into(), lane_name(game.lane)),
        ("score".into(), game.score.to_string()),
        ("lives".into(), game.lives.to_string()),
    ]
}

/// What the screen reader finds on the canvas.
pub fn describe(game: &Game) -> String {
    if game.over {
        host::translate_args(
            "arcade-game-over",
            &[("score".into(), game.score.to_string())],
        )
    } else if game.paused {
        host::translate_args("arcade-paused", &args(game))
    } else {
        host::translate_args("arcade-describe", &args(game))
    }
}

/// A colour with its alpha replaced.
fn with_alpha(color: u32, alpha: u8) -> u32 {
    (color & 0xFFFF_FF00) | u32::from(alpha)
}

/// The stars behind the game: where each is at `time_ms`, still under reduce motion.
pub fn stars(time_ms: u64, reduce_motion: bool) -> Vec<(f32, f32, f32)> {
    let mut seed = 0x9E37_79B9u32;
    (0..28)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let x = (seed % 3200) as f32 / 10.0;
            let y0 = ((seed >> 12) % 1800) as f32 / 10.0;
            let size = if seed.is_multiple_of(5) { 2.0 } else { 1.0 };
            let drift = if reduce_motion {
                0.0
            } else {
                time_ms as f32 / 1000.0 * (6.0 + 6.0 * size)
            };
            (x, (y0 + drift) % HEIGHT, size)
        })
        .collect()
}

/// The frame for `game`, in `palette`'s colours.
pub fn draw(game: &Game, palette: &DashboardPalette, reduce_motion: bool) -> Vec<CanvasOp> {
    let mut f = CanvasFrame::default();
    f.clear(palette.background);
    for (x, y, size) in stars(game.time_ms, reduce_motion) {
        f.rect(x, y, size, size, with_alpha(palette.text, 0x70));
    }
    for lane in 1..LANES {
        let x = WIDTH * lane as f32 / LANES as f32;
        f.line(x, 0.0, x, HEIGHT, 1.0, with_alpha(palette.header_sep, 0xA0));
    }
    let time = game.time_ms as f32 / 1000.0;
    for m in &game.meteors {
        let s = METEOR_SIZE;
        f.ops.push(CanvasOp::Sprite {
            id: METEOR,
            x: lane_x(m.lane) - s / 2.0,
            y: m.y - s / 2.0,
            w: s,
            h: s,
            src: None,
            tint: 0xFFFF_FFFF,
            rotate: if reduce_motion {
                0.0
            } else {
                m.spin + time * 0.4
            },
            flip_x: false,
        });
    }
    let x = lane_x(game.lane);
    if let Some(ms) = game.shot_ms {
        let alpha = (255 - 255 * ms / SHOT_SHOWN_MS) as u8;
        f.line(
            x,
            SHIP_Y - SHIP_SIZE / 2.0,
            x,
            0.0,
            3.0,
            with_alpha(palette.selected, alpha),
        );
    }
    if game.charge_ms > 0 {
        let full = game.charge_ms as f32 / CHARGE_MS as f32;
        let alpha = (60.0 + 160.0 * full) as u8;
        f.circle(
            x,
            SHIP_Y,
            SHIP_SIZE * 0.75,
            with_alpha(palette.selected, alpha),
        );
    }
    f.sprite(
        SHIP,
        x - SHIP_SIZE / 2.0,
        SHIP_Y - SHIP_SIZE / 2.0,
        SHIP_SIZE,
        SHIP_SIZE,
    );
    // The score and the lives, over everything else.
    f.text(6.0, 4.0, 12.0, palette.text, game.score.to_string());
    for life in 0..game.lives {
        let s = 10.0;
        f.sprite(SHIP, WIDTH - 6.0 - s - life as f32 * (s + 3.0), 5.0, s, s);
    }
    let banner = if game.over {
        Some("arcade-hud-over")
    } else if game.paused {
        Some("arcade-hud-paused")
    } else {
        None
    };
    if let Some(key) = banner {
        f.rect(
            0.0,
            HEIGHT / 2.0 - 14.0,
            WIDTH,
            28.0,
            with_alpha(palette.background, 0xC0),
        );
        f.ops.push(CanvasOp::Text {
            x: WIDTH / 2.0,
            y: HEIGHT / 2.0 - 9.0,
            size: 16.0,
            color: palette.text,
            text: host::translate(key),
            align: TextAlign::Center,
        });
    }
    f.ops
}

/// The sounds and words for what happened.
pub fn react(happenings: &[Happening], game: &Game, frame: &mut CanvasFrame) {
    for happening in happenings {
        match *happening {
            Happening::Warned { lane } => {
                frame.play(WHOOSH, lane_voice(lane), 0.8, lane_pan(lane));
            }
            Happening::Destroyed { lane } => {
                frame.sounds.push(SoundOp::Stop {
                    voice: lane_voice(lane),
                });
                frame.play(SHOT, SHOT_VOICE, 0.7, lane_pan(lane));
            }
            Happening::Fizzled => {}
            Happening::Hit { lane } => {
                frame.sounds.push(SoundOp::Stop {
                    voice: lane_voice(lane),
                });
                frame.play(HIT, HIT_VOICE, 1.0, lane_pan(lane));
            }
            Happening::Passed { lane } => {
                frame.play(POINT, POINT_VOICE, 0.25, lane_pan(lane));
            }
            Happening::Charged => {
                frame.play(CHARGED, CHARGE_VOICE, 0.5, lane_pan(game.lane));
            }
            Happening::Milestone { score } => {
                frame.say(host::translate_args(
                    "arcade-score",
                    &[("score".into(), score.to_string())],
                ));
            }
            Happening::Moved { .. } => {}
            Happening::Paused | Happening::GameOver { .. } => {
                frame.sounds.push(SoundOp::StopAll);
                frame.say(describe(game));
            }
            Happening::Resumed | Happening::Restarted => {
                frame.say(describe(game));
            }
        }
    }
}

/// The control a canvas event is, if any. A key the keyboard repeats is not a
/// new press.
pub fn control_of(event: &CanvasEvent) -> Option<Control> {
    match *event {
        CanvasEvent::KeyDown { repeat: true, .. } => None,
        CanvasEvent::KeyDown { key, .. } => match key {
            DashboardKeysym::Left => Some(Control::Left),
            DashboardKeysym::Right => Some(Control::Right),
            DashboardKeysym::Char(' ') => Some(Control::Charge),
            DashboardKeysym::Escape => Some(Control::Pause),
            DashboardKeysym::Enter => Some(Control::Restart),
            _ => None,
        },
        CanvasEvent::KeyUp(DashboardKeysym::Char(' ')) => Some(Control::Fire),
        _ => None,
    }
}

pub struct Arcade {
    game: Game,
    best: u32,
    /// The best score the list last showed.
    shown_best: u32,
    palette: DashboardPalette,
}

impl Plugin for Arcade {
    fn new() -> Self {
        Arcade {
            game: Game::new(0x2545_F491),
            best: 0,
            shown_best: 0,
            palette: DashboardPalette {
                background: 0x0B0E1AFF,
                text: 0xE8E8E8FF,
                header_sep: 0x3A4060FF,
                selected: 0x5AA0E0FF,
                ext_search: 0x4A4A2AFF,
                scroll_search: 0x2A4A2AFF,
                error: 0xFF5555FF,
            },
        }
    }

    fn describe(&self) -> Descriptor {
        Descriptor {
            name: NAME.into(),
            display_name: host::translate("arcade-display-name"),
            dashboard_kind: DashboardKind::Interactive,
            manual_dashboard_entry_allowed: true,
            ..Default::default()
        }
    }

    fn fetch(&mut self) -> Vec<FfonElement> {
        self.shown_best = self.best;
        let mut rows = vec![FfonElement::new_str(host::translate("arcade-play"))];
        if self.best > 0 {
            rows.push(FfonElement::new_str(host::translate_args(
                "arcade-best",
                &[("score".into(), self.best.to_string())],
            )));
        }
        rows
    }

    fn poll(&mut self) -> PollResult {
        PollResult {
            at_root: true,
            dashboard_here: true,
            // A new best score is shown when the user comes back to the list.
            needs_refresh: self.best != self.shown_best,
            ..Default::default()
        }
    }

    fn current_path(&self) -> &str {
        "/"
    }

    /// What an app from before canvases shows.
    fn dashboard_render(&mut self, cols: u16, rows: u16) -> Frame {
        canvas::needs_newer_app(cols, rows, &host::translate("arcade-needs-newer-app")).into()
    }

    /// Leaving pauses the game, so it waits where it was.
    fn leave_dashboard(&mut self) {
        if self.game.running() {
            self.game.control(Control::Pause);
        }
    }

    fn canvas_spec(&mut self) -> Option<CanvasSpec> {
        let asset = |file: &str| sicompass_sdk::plugin::assets::uri(NAME, file);
        let sprite = |id, file: &str| Sprite {
            id,
            source: SpriteSource::Asset(asset(file)),
        };
        let sound = |id, file: &str| Sound {
            id,
            source: SoundSource::Asset(asset(file)),
        };
        Some(CanvasSpec {
            size: CanvasSize::Fit {
                width: WIDTH,
                height: HEIGHT,
            },
            sprites: vec![sprite(SHIP, "ship.png"), sprite(METEOR, "meteor.png")],
            sounds: vec![
                sound(WHOOSH, "whoosh.wav"),
                sound(SHOT, "shot.wav"),
                sound(HIT, "hit.wav"),
                sound(CHARGED, "charged.wav"),
                sound(POINT, "score.wav"),
            ],
            smooth: false,
            description: describe(&self.game),
        })
    }

    fn canvas_frame(&mut self, input: CanvasInput) -> CanvasFrame {
        if let Some(palette) = input.palette {
            self.palette = palette;
        }
        let mut happened = Vec::new();
        for control in input.events.iter().filter_map(control_of) {
            happened.extend(self.game.control(control));
        }
        // Away from the window the game waits.
        if !input.focused && self.game.running() {
            happened.extend(self.game.control(Control::Pause));
        }
        happened.extend(self.game.advance(input.dt_ms));
        self.best = self.best.max(self.game.score);

        let mut frame = CanvasFrame::default();
        react(&happened, &self.game, &mut frame);
        frame.ops = draw(&self.game, &self.palette, input.reduce_motion);
        frame.description = Some(describe(&self.game));
        frame.idle = !self.game.running();
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(game: &mut Game, ms: u32) -> Vec<Happening> {
        let mut out = Vec::new();
        for _ in 0..ms / 50 {
            out.extend(game.advance(50));
        }
        out
    }

    #[test]
    fn the_ship_moves_between_the_three_lanes_and_no_further() {
        let mut g = Game::new(1);
        assert_eq!(g.lane, 1);
        assert_eq!(g.control(Control::Left), vec![Happening::Moved { lane: 0 }]);
        assert!(g.control(Control::Left).is_empty());
        g.control(Control::Right);
        assert_eq!(
            g.control(Control::Right),
            vec![Happening::Moved { lane: 2 }]
        );
        assert!(g.control(Control::Right).is_empty());
    }

    #[test]
    fn a_meteor_is_heard_in_its_lane_two_seconds_before_it_arrives() {
        let mut g = Game::new(7);
        let mut warned_at = None;
        let mut arrived_at = None;
        for step in 0..1000 {
            for h in g.advance(10) {
                match h {
                    Happening::Warned { lane } if warned_at.is_none() => {
                        warned_at = Some((step, lane));
                    }
                    Happening::Hit { lane } | Happening::Passed { lane }
                        if arrived_at.is_none() =>
                    {
                        arrived_at = Some((step, lane));
                    }
                    _ => {}
                }
            }
            if arrived_at.is_some() {
                break;
            }
        }
        let (warned, lane) = warned_at.unwrap();
        let (arrived, same_lane) = arrived_at.unwrap();
        assert_eq!(lane, same_lane);
        let ms = (arrived - warned) * 10;
        assert!((1950..=2050).contains(&ms), "{ms} ms");
    }

    #[test]
    fn a_meteor_in_the_ship_s_lane_hits_and_one_beside_it_scores() {
        let mut g = Game::new(3);
        g.meteors.push(Meteor {
            lane: 1,
            y: SHIP_Y - REACH - 1.0,
            spin: 0.0,
            warned: true,
            passed: false,
        });
        g.meteors.push(Meteor {
            lane: 0,
            y: SHIP_Y - REACH - 1.0,
            spin: 0.0,
            warned: true,
            passed: false,
        });
        let out = g.advance(50);
        assert!(out.contains(&Happening::Hit { lane: 1 }), "{out:?}");
        assert!(out.contains(&Happening::Passed { lane: 0 }), "{out:?}");
        assert_eq!((g.lives, g.score), (LIVES - 1, 1));
        assert_eq!(g.meteors.iter().filter(|m| m.lane == 1).count(), 0);
    }

    #[test]
    fn a_full_shield_breaks_the_first_meteor_up_the_lane_and_a_short_one_fizzles() {
        let mut g = Game::new(5);
        for y in [40.0, 90.0] {
            g.meteors.push(Meteor {
                lane: 1,
                y,
                spin: 0.0,
                warned: false,
                passed: false,
            });
        }
        g.spawn_in_ms = 10_000;
        g.control(Control::Charge);
        g.advance(100);
        assert_eq!(g.control(Control::Fire), vec![Happening::Fizzled]);
        g.control(Control::Charge);
        let charged = run(&mut g, CHARGE_MS + 50);
        assert_eq!(
            charged.iter().filter(|h| **h == Happening::Charged).count(),
            1
        );
        let upper = g.meteors[0].y;
        assert_eq!(
            g.control(Control::Fire),
            vec![Happening::Destroyed { lane: 1 }]
        );
        assert_eq!(g.score, 2);
        // The lower one went, the one behind it is still coming.
        assert_eq!(g.meteors.len(), 1);
        assert_eq!(g.meteors[0].y, upper);
    }

    #[test]
    fn every_fifth_point_is_said() {
        let mut g = Game::new(5);
        g.score = 4;
        let mut out = Vec::new();
        g.add_points(2, &mut out);
        assert_eq!(out, vec![Happening::Milestone { score: 5 }]);
        out.clear();
        g.add_points(1, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn three_hits_end_the_game_and_enter_starts_another() {
        let mut g = Game::new(11);
        g.lives = 1;
        g.meteors.push(Meteor {
            lane: 1,
            y: SHIP_Y - REACH - 0.5,
            spin: 0.0,
            warned: true,
            passed: false,
        });
        let out = g.advance(20);
        assert!(out.contains(&Happening::GameOver { score: 0 }), "{out:?}");
        assert!(g.over && !g.running());
        assert!(g.advance(1000).is_empty(), "time stands still");
        assert!(g.control(Control::Left).is_empty());
        assert_eq!(g.control(Control::Restart), vec![Happening::Restarted]);
        assert_eq!((g.lives, g.score, g.over), (LIVES, 0, false));
    }

    #[test]
    fn a_paused_game_stands_still_and_a_stall_is_not_a_jump() {
        let mut g = Game::new(9);
        run(&mut g, 500);
        let time = g.time_ms;
        assert_eq!(g.control(Control::Pause), vec![Happening::Paused]);
        assert!(g.advance(5000).is_empty());
        assert_eq!(g.time_ms, time);
        g.control(Control::Pause);
        g.advance(60_000);
        assert_eq!(g.time_ms, time + u64::from(MAX_CATCH_UP_MS));
    }

    #[test]
    fn the_same_seed_is_the_same_game() {
        let mut a = Game::new(42);
        let mut b = Game::new(42);
        run(&mut a, 8000);
        run(&mut b, 8000);
        assert_eq!(a, b);
        assert!(!a.meteors.is_empty());
    }

    #[test]
    fn it_gets_faster_and_busier_as_the_score_grows_up_to_a_limit() {
        assert!(speed(10) > speed(0));
        assert_eq!(speed(1000), 150.0);
        assert!(spawn_every_ms(10) < spawn_every_ms(0));
        assert_eq!(spawn_every_ms(1000), 650);
    }

    #[test]
    fn a_key_held_down_is_one_press_and_space_charges_until_let_go() {
        let down = |key, repeat| CanvasEvent::KeyDown {
            key,
            ctrl: false,
            shift: false,
            alt: false,
            repeat,
        };
        assert_eq!(
            control_of(&down(DashboardKeysym::Left, false)),
            Some(Control::Left)
        );
        assert_eq!(control_of(&down(DashboardKeysym::Left, true)), None);
        assert_eq!(
            control_of(&down(DashboardKeysym::Char(' '), false)),
            Some(Control::Charge)
        );
        assert_eq!(
            control_of(&CanvasEvent::KeyUp(DashboardKeysym::Char(' '))),
            Some(Control::Fire)
        );
        assert_eq!(control_of(&CanvasEvent::KeyUp(DashboardKeysym::Left)), None);
    }

    #[test]
    fn the_stars_hold_still_under_reduce_motion_and_rocks_do_not_turn() {
        assert_eq!(stars(0, true), stars(5000, true));
        assert_ne!(stars(0, false), stars(5000, false));
        let mut g = Game::new(1);
        g.meteors.push(Meteor {
            lane: 0,
            y: 50.0,
            spin: 0.3,
            warned: false,
            passed: false,
        });
        g.time_ms = 4000;
        let rotation = |reduce| {
            draw(&g, &Arcade::new().palette, reduce)
                .iter()
                .find_map(|op| match op {
                    CanvasOp::Sprite {
                        id: METEOR, rotate, ..
                    } => Some(*rotate),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(rotation(true), 0.0);
        assert_ne!(rotation(false), 0.0);
    }

    #[test]
    fn whooshes_are_panned_to_their_lane_and_a_broken_meteor_s_is_stopped() {
        let g = Game::new(1);
        let mut frame = CanvasFrame::default();
        react(
            &[
                Happening::Warned { lane: 0 },
                Happening::Destroyed { lane: 0 },
            ],
            &g,
            &mut frame,
        );
        assert_eq!(
            frame.sounds,
            vec![
                SoundOp::Play {
                    clip: WHOOSH,
                    voice: lane_voice(0),
                    gain: 0.8,
                    pan: -0.9,
                    looped: false,
                },
                SoundOp::Stop {
                    voice: lane_voice(0)
                },
                SoundOp::Play {
                    clip: SHOT,
                    voice: SHOT_VOICE,
                    gain: 0.7,
                    pan: -0.9,
                    looped: false,
                },
            ]
        );
    }

    #[test]
    fn the_plugin_pauses_away_from_the_window_and_says_so() {
        let mut arcade = Arcade::new();
        let input = |focused, events| CanvasInput {
            width: WIDTH,
            height: HEIGHT,
            px_per_unit: 4.0,
            dt_ms: 16,
            now_ms: 0,
            events,
            held: Vec::new(),
            palette: None,
            reduce_motion: false,
            focused,
        };
        let frame = arcade.canvas_frame(input(true, Vec::new()));
        assert!(!frame.idle);
        // Outside sicompass a translation is its own key.
        assert_eq!(frame.description.as_deref(), Some("arcade-describe"));
        let frame = arcade.canvas_frame(input(false, Vec::new()));
        assert!(frame.idle);
        assert_eq!(frame.announce.as_deref(), Some("arcade-paused"));
        assert!(frame.sounds.contains(&SoundOp::StopAll));
    }

    #[test]
    fn a_new_best_score_asks_for_the_list_again() {
        let mut arcade = Arcade::new();
        assert_eq!(arcade.fetch().len(), 1);
        assert!(!arcade.poll().needs_refresh);
        arcade.best = 7;
        assert!(arcade.poll().needs_refresh);
        let rows = arcade.fetch();
        // Outside sicompass a translation is its own key.
        assert_eq!(rows[1], FfonElement::new_str("arcade-best"));
        assert!(!arcade.poll().needs_refresh);
    }

    #[test]
    fn its_spec_passes_the_app_s_checks_and_names_only_its_own_assets() {
        let spec = Arcade::new().canvas_spec().unwrap();
        assert_eq!(canvas::check_spec(&spec), Ok(()));
        for source in spec
            .sprites
            .iter()
            .map(|s| match &s.source {
                SpriteSource::Asset(uri) => uri.clone(),
                other => panic!("{other:?}"),
            })
            .chain(spec.sounds.iter().map(|s| match &s.source {
                SoundSource::Asset(uri) => uri.clone(),
                other => panic!("{other:?}"),
            }))
        {
            let file = source
                .strip_prefix("asset:arcade/")
                .unwrap_or_else(|| panic!("{source}"));
            assert!(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets")
                    .join(file)
                    .is_file(),
                "{file} is in assets/"
            );
        }
    }

    const LOCALES: [(&str, &str); 4] = [
        ("en-US", include_str!("../locales/en-US.ftl")),
        ("nl-BE", include_str!("../locales/nl-BE.ftl")),
        ("fr-BE", include_str!("../locales/fr-BE.ftl")),
        ("de-BE", include_str!("../locales/de-BE.ftl")),
    ];

    fn ids(ftl: &str) -> Vec<&str> {
        ftl.lines()
            .filter_map(|l| l.split_once(" = ").map(|(id, _)| id))
            .collect()
    }

    #[test]
    fn every_language_has_every_string_prefixed_and_without_dashes_or_semicolons() {
        let en = ids(LOCALES[0].1);
        assert!(en.iter().all(|id| id.starts_with("arcade-")), "{en:?}");
        for (locale, ftl) in &LOCALES {
            assert_eq!(ids(ftl), en, "{locale} has drifted from en-US");
            for line in ftl.lines() {
                assert!(!line.contains('—'), "{locale}: an em dash in {line}");
                assert!(!line.contains(';'), "{locale}: a semicolon in {line}");
            }
        }
    }
}
