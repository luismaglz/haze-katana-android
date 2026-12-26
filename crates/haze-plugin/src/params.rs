//! Host parameters. Each one is an engine parameter in the engine's own units, stored in the
//! same atomic the audio thread reads. Ids are saved in DAW projects: only ever append.

use haze_dsp::P;

/// Id of the "Library preset" parameter; engine parameters use their index in `TABLE`.
pub const PRESET_ID: u32 = 1000;
/// Id of the bypass switch the host knows as such.
pub const BYPASS_ID: u32 = 1001;

#[derive(Clone, Copy)]
pub enum Kind {
    /// 0..1 shown as 0..100 %
    Pct,
    /// plain number with a unit
    Unit(&'static str),
    Switch,
    /// stepped: the label of each value, from `min` in steps of 1
    Steps(&'static [&'static str]),
}

pub struct Def {
    pub p: P,
    pub name: &'static str,
    pub module: &'static str,
    pub min: f32,
    pub max: f32,
    pub kind: Kind,
}

const fn pct(p: P, name: &'static str, module: &'static str) -> Def {
    Def {
        p,
        name,
        module,
        min: 0.0,
        max: 1.0,
        kind: Kind::Pct,
    }
}
const fn switch(p: P, name: &'static str, module: &'static str) -> Def {
    Def {
        p,
        name,
        module,
        min: 0.0,
        max: 1.0,
        kind: Kind::Switch,
    }
}
const fn num(
    p: P,
    name: &'static str,
    module: &'static str,
    min: f32,
    max: f32,
    unit: &'static str,
) -> Def {
    Def {
        p,
        name,
        module,
        min,
        max,
        kind: Kind::Unit(unit),
    }
}
const fn steps(
    p: P,
    name: &'static str,
    module: &'static str,
    labels: &'static [&'static str],
) -> Def {
    Def {
        p,
        name,
        module,
        min: 0.0,
        max: (labels.len() - 1) as f32,
        kind: Kind::Steps(labels),
    }
}

const VOICINGS: &[&str] = &haze_dsp::blocks::VOICINGS;
const DRIVES: &[&str] = &[
    "T-Scream",
    "Klon",
    "Blues Driver",
    "RAT",
    "Muff",
    "Metal Zone",
    "Clean Boost",
    "Mid Boost",
    "Treble Boost",
];

pub static TABLE: &[Def] = &[
    steps(P::AmpVoicing, "Amp type", "Amp", VOICINGS),
    pct(P::AmpGain, "Gain", "Amp"),
    pct(P::AmpBass, "Bass", "Amp"),
    pct(P::AmpMid, "Middle", "Amp"),
    pct(P::AmpTreble, "Treble", "Amp"),
    pct(P::AmpPresence, "Presence", "Amp"),
    pct(P::AmpResonance, "Resonance", "Amp"),
    pct(P::AmpMaster, "Volume", "Amp"),
    pct(P::AmpSag, "Sag", "Amp"),
    switch(P::CabOn, "Cabinet on", "Cabinet"),
    steps(
        P::CabIr,
        "Cabinet",
        "Cabinet",
        &["1x12", "2x12", "4x12", "Preset IR", "8x10 Bass"],
    ),
    switch(P::GateOn, "Gate on", "Gate"),
    num(
        P::GateThreshDb,
        "Gate threshold",
        "Gate",
        -80.0,
        -30.0,
        "dB",
    ),
    switch(P::DriveOn, "Drive on", "Drive"),
    steps(P::DriveModel, "Drive type", "Drive", DRIVES),
    pct(P::DriveAmt, "Drive", "Drive"),
    pct(P::DriveTone, "Drive tone", "Drive"),
    pct(P::DriveLevel, "Drive level", "Drive"),
    switch(P::CompOn, "Comp on", "Comp"),
    switch(P::ModOn, "Mod on", "Mod"),
    num(P::ModRate, "Mod rate", "Mod", 0.1, 8.0, "Hz"),
    pct(P::ModDepth, "Mod depth", "Mod"),
    pct(P::ModMix, "Mod mix", "Mod"),
    switch(P::DelayOn, "Delay on", "Delay"),
    num(P::DelayMs, "Delay time", "Delay", 1.0, 2000.0, "ms"),
    pct(P::DelayFeedback, "Delay feedback", "Delay"),
    num(P::DelayMix, "Delay level", "Delay", 0.0, 1.2, ""),
    switch(P::Delay2On, "Delay 2 on", "Delay"),
    switch(P::ReverbOn, "Reverb on", "Reverb"),
    num(P::ReverbTime, "Reverb time", "Reverb", 0.1, 10.0, "s"),
    num(P::ReverbMix, "Reverb level", "Reverb", 0.0, 1.0, ""),
    num(P::InputGainDb, "Input gain", "Global", -24.0, 24.0, "dB"),
    switch(P::InputAuto, "Input auto level", "Global"),
    num(P::HumHz, "Hum filter", "Global", 0.0, 60.0, "Hz"),
    switch(P::Limiter, "Limiter", "Global"),
    num(P::OutGainDb, "Output", "Global", -48.0, 6.0, "dB"),
];

/// "On" or "Off" as a switch's value.
pub fn switch_value(s: &str) -> Option<f64> {
    let on = s.trim().eq_ignore_ascii_case("on");
    (on || s.trim().eq_ignore_ascii_case("off")).then_some(f64::from(on))
}

impl Def {
    pub fn stepped(&self) -> bool {
        matches!(self.kind, Kind::Switch | Kind::Steps(_))
    }

    pub fn clamp(&self, v: f64) -> f32 {
        let v = if v.is_finite() { v as f32 } else { self.min };
        let v = v.clamp(self.min, self.max);
        if self.stepped() {
            v.round()
        } else {
            v
        }
    }

    pub fn text(&self, v: f64, w: &mut impl std::fmt::Write) -> std::fmt::Result {
        match self.kind {
            Kind::Pct => write!(w, "{:.0} %", v * 100.0),
            Kind::Unit("") => write!(w, "{v:.2}"),
            Kind::Unit(u) => write!(w, "{v:.1} {u}"),
            Kind::Switch => w.write_str(if v >= 0.5 { "On" } else { "Off" }),
            Kind::Steps(l) => w.write_str(l[(self.clamp(v) as usize).min(l.len() - 1)]),
        }
    }

    pub fn parse(&self, s: &str) -> Option<f64> {
        let s = s.trim();
        match self.kind {
            Kind::Switch if s.eq_ignore_ascii_case("on") => Some(1.0),
            Kind::Switch if s.eq_ignore_ascii_case("off") => Some(0.0),
            Kind::Steps(l) => l
                .iter()
                .position(|x| x.eq_ignore_ascii_case(s))
                .map(|i| i as f64),
            _ => {
                let n = s.split_whitespace().next()?.trim_end_matches('%');
                let n: f64 = n.parse().ok()?;
                Some(if matches!(self.kind, Kind::Pct) {
                    n / 100.0
                } else {
                    n
                })
            }
        }
    }
}
