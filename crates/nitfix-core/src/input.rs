use serde::{Deserialize, Serialize};

/// macOS virtual key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key(pub u16);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mods {
    pub command: bool,
    pub shift: bool,
    pub option: bool,
    pub control: bool,
    pub function: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Other(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyEvent {
    pub key: Key,
    pub mods: Mods,
    pub repeat: bool,
}

/// One event from the shared tap. Points are global, top-left origin.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    KeyDown(KeyEvent),
    KeyUp(KeyEvent),
    ModsChanged {
        key: Key,
        mods: Mods,
    },
    MediaKey {
        code: u8,
        down: bool,
        repeat: bool,
        mods: Mods,
    },
    MouseDown {
        button: MouseButton,
        at: (f64, f64),
        mods: Mods,
        clicks: u8,
    },
    MouseUp {
        button: MouseButton,
        at: (f64, f64),
        mods: Mods,
    },
    MouseMoved {
        at: (f64, f64),
    },
    MouseDragged {
        button: MouseButton,
        at: (f64, f64),
    },
    Scroll {
        dx: f64,
        dy: f64,
        at: (f64, f64),
        mods: Mods,
        momentum: bool,
    },
    /// Any trackpad gesture, such as a swipe or a pinch. Only locks need it.
    Gesture,
}

/// Event posted in place of a consumed one. The tap ignores its own events.
#[derive(Clone, Debug, PartialEq)]
pub enum Synth {
    KeyTap {
        key: Key,
        mods: Mods,
    },
    KeyDown {
        key: Key,
        mods: Mods,
    },
    KeyUp {
        key: Key,
        mods: Mods,
    },
    Click {
        button: MouseButton,
        at: (f64, f64),
        mods: Mods,
    },
    /// A press without its release. Something has to release it, or the button stays stuck.
    Press {
        button: MouseButton,
        at: (f64, f64),
    },
    Release {
        button: MouseButton,
        at: (f64, f64),
        mods: Mods,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Consume,
    Replace(Vec<Synth>),
}

/// Runs on the tap thread, so it must decide from its own state and `front` alone.
/// Slow work goes to the engine through `Host::post`.
pub trait InputFilter: Send {
    fn on_input(&mut self, input: &Input, front: Option<&str>) -> Verdict;
}
