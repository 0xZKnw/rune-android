//! Rune Mobile: a Rune (Rust) Android app for LFM3 on the phone and the Rune Desktop agent
//! companion, following Trellis Desktop 3's Estampe (Woodcut) art direction.

mod app;
mod http;
mod landscape;
mod local;
mod local_engine;
mod platform;
mod prefs;
mod remote;
mod theme;
mod ui;

use rune::{App, AppSpec, Tx, Waker};

pub use app::State;

fn setup(state: &mut State, waker: Waker) {
    state.setup(waker);
}

fn poll(state: &mut State, now: f64, tx: &mut Tx) -> bool {
    state.poll(now, tx)
}

pub fn start() {
    let spec = AppSpec {
        poll: Some(poll),
        setup: Some(setup),
        fonts: &[
            include_bytes!("../fonts/SchibstedGrotesk.ttf"),
            include_bytes!("../fonts/SchibstedGrotesk-Italic.ttf"),
            include_bytes!("../fonts/OpenMono-Regular.ttf"),
            include_bytes!("../fonts/OpenMono-Medium.ttf"),
            include_bytes!("../fonts/OpenMono-SemiBold.ttf"),
            include_bytes!("../fonts/OpenMono-Bold.ttf"),
        ],
        families: ("Schibsted Grotesk", "OpenMono"),
        ..AppSpec::new("Rune", (390.0, 844.0), State::new, ui::view)
    };
    App::new(spec).run();
}

rune::android_main!(start);
