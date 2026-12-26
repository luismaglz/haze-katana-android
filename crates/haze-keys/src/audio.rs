//! The sound of the keyboard over USB: to the headphones of the computer and to a WAV file.
//! No stream is open, and nothing wakes up, until one of the two is asked for.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The only rate the PSR-E473 has.
const RATE: u32 = 44_100;
/// USB name of its sound card.
const CARD: &str = "Digital Keyboard";
/// Try again this often while the sound is wanted and cannot be had.
const AGAIN: Duration = Duration::from_secs(2);
/// Samples on each side of the read position.
const HALF: usize = 16;
const TAPS: usize = 2 * HALF;
/// Kernels per sample.
const PHASES: usize = 256;
/// Furthest the read speed strays: 0.1 %, under 2 cents.
const MAX_PULL: f64 = 1e-3;
/// Frames waiting for the output: at first, and at most when the computer is busy.
const RESERVE: (usize, usize) = (256, 2048);
/// Below this nobody plays, and a step is not heard.
const QUIET: f32 = 2e-3;

type Frame = [f32; 2];

pub enum Cmd {
    /// the keyboard in the headphones
    Listen(bool),
    /// 1.0: as it comes
    Volume(f32),
    /// write a WAV file; None: finish it
    Record(Option<PathBuf>),
    /// a stream broke: the cable, or the sound server
    Lost,
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// milliseconds from the card to the headphones
    Listening(f32),
    Silent,
    /// why there is no sound; asked for again by itself
    Failed(&'static str),
    /// a finished file and how many frames did not make it there
    Recorded(PathBuf, u64),
    RecordFailed(String),
}

pub struct Audio {
    tx: Sender<Cmd>,
    thread: Option<JoinHandle<()>>,
}

impl Audio {
    pub fn start(emit: impl Fn(Event) + Send + 'static) -> Audio {
        let (tx, rx) = channel();
        let back = tx.clone();
        let thread = std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || Desk::new(back, Box::new(emit)).run(rx))
            .ok();
        Audio { tx, thread }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What the callbacks and the desk both see.
struct Shared {
    gain: AtomicU32,
    /// fade out, the stream is about to close
    leave: AtomicBool,
    left: AtomicBool,
    /// frames the reserve holds now
    reserve: AtomicUsize,
    /// frames that found the file's ring full
    dropped: AtomicUsize,
}

struct File {
    path: PathBuf,
    out: hound::WavWriter<std::io::BufWriter<std::fs::File>>,
    ring: rtrb::Consumer<Frame>,
    flushed: Instant,
}

struct Streams {
    _in: cpal::Stream,
    out: Option<cpal::Stream>,
}

struct Desk {
    tx: Sender<Cmd>,
    emit: Box<dyn Fn(Event) + Send>,
    shared: Arc<Shared>,
    listen: bool,
    file: Option<File>,
    streams: Option<Streams>,
    told: Option<Event>,
}

impl Desk {
    fn new(tx: Sender<Cmd>, emit: Box<dyn Fn(Event) + Send>) -> Desk {
        Desk {
            tx,
            emit,
            shared: Arc::new(Shared {
                gain: AtomicU32::new(1f32.to_bits()),
                leave: AtomicBool::new(false),
                left: AtomicBool::new(false),
                reserve: AtomicUsize::new(0),
                dropped: AtomicUsize::new(0),
            }),
            listen: false,
            file: None,
            streams: None,
            told: None,
        }
    }

    /// The same news twice is no news.
    fn tell(&mut self, e: Event) {
        if self.told.as_ref() != Some(&e) {
            self.told = Some(e.clone());
            (self.emit)(e);
        }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            let cmd = if self.file.is_some() {
                rx.recv_timeout(Duration::from_millis(100))
            } else if self.listen && self.streams.is_none() {
                rx.recv_timeout(AGAIN)
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match cmd {
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    self.write();
                    if self.listen && self.streams.is_none() {
                        self.open(None);
                    }
                }
                Ok(Cmd::Volume(v)) => {
                    let v = if v.is_finite() {
                        v.clamp(0.0, 4.0)
                    } else {
                        1.0
                    };
                    self.shared.gain.store(v.to_bits(), Relaxed);
                }
                Ok(Cmd::Listen(on)) => {
                    if on != self.listen {
                        self.listen = on;
                        self.told = None;
                        // a file being written keeps what it has and goes on in the new stream
                        self.reopen();
                    }
                    if !on {
                        self.tell(Event::Silent);
                    }
                }
                Ok(Cmd::Record(Some(path))) => {
                    self.finish();
                    self.record(path);
                }
                Ok(Cmd::Record(None)) => {
                    self.finish();
                    if !self.listen {
                        self.close();
                    }
                }
                Ok(Cmd::Lost) => {
                    self.close();
                    self.finish();
                    if self.listen {
                        self.tell(Event::Failed("The sound of the Yamaha stopped"));
                    }
                }
            }
        }
        self.close();
        self.finish();
    }

    fn close(&mut self) {
        let Some(s) = self.streams.take() else { return };
        if s.out.is_some() {
            // closing in the middle of a note is a click
            self.shared.leave.store(true, Relaxed);
            let from = Instant::now();
            while !self.shared.left.load(Relaxed) && from.elapsed() < Duration::from_millis(80) {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(s);
        self.shared.leave.store(false, Relaxed);
        self.shared.left.store(false, Relaxed);
    }

    /// Streams for what is wanted now.
    fn reopen(&mut self) {
        self.close();
        let ring = self.file.is_some().then(|| {
            self.write();
            rtrb::RingBuffer::new(RATE as usize * 4)
        });
        let tx = ring.map(|(tx, rx)| {
            if let Some(f) = &mut self.file {
                f.ring = rx;
            }
            tx
        });
        if self.listen || tx.is_some() {
            self.open(tx);
        }
    }

    fn open(&mut self, file: Option<rtrb::Producer<Frame>>) {
        match self.connect(file) {
            Ok((s, latency)) => {
                self.streams = Some(s);
                if self.listen {
                    self.tell(Event::Listening(latency));
                }
            }
            Err(e) => {
                if self.listen {
                    self.tell(Event::Failed(e));
                }
                if let Some(f) = self.file.take() {
                    drop(f.out);
                    let _ = std::fs::remove_file(f.path);
                    (self.emit)(Event::RecordFailed(e.into()));
                }
            }
        }
    }

    fn connect(&self, file: Option<rtrb::Producer<Frame>>) -> Result<(Streams, f32), &'static str> {
        const NO_CARD: &str = "No sound from the Yamaha: check the USB cable";
        const BUSY: &str = "Another program is using the sound of the Yamaha";
        let host = cpal::default_host();
        if self.listen && output_is_keyboard(&host) {
            return Err("The computer plays through the Yamaha: choose headphones in the system");
        }
        let card = find_card(&host)?.ok_or(if present() { BUSY } else { NO_CARD })?;
        let format = card.default_input_config().map_err(|_| BUSY)?;
        let (ring_tx, ring_rx) = rtrb::RingBuffer::new(RATE as usize / 2);
        let ring_tx = self.listen.then_some(ring_tx);
        let sink = Sink {
            ring: ring_tx,
            file,
            shared: self.shared.clone(),
            promoted: false,
        };
        let config = |channels: u16, frames: u32| cpal::StreamConfig {
            channels,
            sample_rate: cpal::SampleRate(RATE),
            buffer_size: cpal::BufferSize::Fixed(frames),
        };
        // on ALSA the period is a quarter of this: 128 frames, with 9 ms to be late
        let size = if cfg!(target_os = "linux") { 512 } else { 256 };
        let c = config(format.channels(), size);
        let input = match format.sample_format() {
            SampleFormat::I16 => input::<i16>(&card, &c, sink, self.tx.clone()),
            SampleFormat::I32 => input::<i32>(&card, &c, sink, self.tx.clone()),
            SampleFormat::F32 => input::<f32>(&card, &c, sink, self.tx.clone()),
            _ => return Err(BUSY),
        }
        .map_err(|_| BUSY)?;
        input.play().map_err(|_| BUSY)?;
        if !self.listen {
            return Ok((
                Streams {
                    _in: input,
                    out: None,
                },
                0.0,
            ));
        }

        const NO_OUT: &str = "The computer has no sound output";
        let dev = host.default_output_device().ok_or(NO_OUT)?;
        let format = dev.default_output_config().map_err(|_| NO_OUT)?;
        let size = 256;
        let c = config(format.channels().max(1), size);
        let flow = Flow::new(ring_rx, self.shared.clone());
        let out = match format.sample_format() {
            SampleFormat::I16 => output::<i16>(&dev, &c, flow, self.tx.clone()),
            SampleFormat::I32 => output::<i32>(&dev, &c, flow, self.tx.clone()),
            SampleFormat::F32 => output::<f32>(&dev, &c, flow, self.tx.clone()),
            _ => return Err(NO_OUT),
        }
        .map_err(|_| NO_OUT)?;
        out.play().map_err(|_| NO_OUT)?;
        // a period of the card, the reserve, the filter and the output's buffer
        let frames = 128 + RESERVE.0 + HALF + size as usize;
        let streams = Streams {
            _in: input,
            out: Some(out),
        };
        Ok((streams, frames as f32 / RATE as f32 * 1000.0))
    }

    fn record(&mut self, path: PathBuf) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        let out = made
            .map_err(|e| e.to_string())
            .and_then(|_| hound::WavWriter::create(&path, spec).map_err(|e| e.to_string()));
        match out {
            Ok(out) => {
                self.shared.dropped.store(0, Relaxed);
                self.file = Some(File {
                    path,
                    out,
                    ring: rtrb::RingBuffer::new(1).1,
                    flushed: Instant::now(),
                });
                self.reopen();
            }
            Err(e) => (self.emit)(Event::RecordFailed(e)),
        }
    }

    /// Move what has come to the disk.
    fn write(&mut self) {
        let Some(f) = &mut self.file else { return };
        let mut result = Ok(());
        while let Ok(frame) = f.ring.pop() {
            for x in frame {
                // the way i16 became f32, backwards: bit for bit
                let x = (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
                result = result.and_then(|_| f.out.write_sample(x));
            }
        }
        // a program that is killed leaves a file that plays
        if f.flushed.elapsed() > Duration::from_secs(2) {
            f.flushed = Instant::now();
            result = result.and_then(|_| f.out.flush());
        }
        if let Err(e) = result {
            self.file = None;
            (self.emit)(Event::RecordFailed(e.to_string()));
        }
    }

    fn finish(&mut self) {
        self.write();
        let Some(f) = self.file.take() else { return };
        let lost = self.shared.dropped.load(Relaxed) as u64;
        (self.emit)(match f.out.finalize() {
            Ok(()) => Event::Recorded(f.path, lost),
            Err(e) => Event::RecordFailed(e.to_string()),
        });
    }
}

/// ALSA's short name of the keyboard's card, e.g. `Keyboard`.
#[cfg(target_os = "linux")]
fn card_id() -> Option<String> {
    // " 4 [Keyboard       ]: USB-Audio - Digital Keyboard"
    let cards = std::fs::read_to_string("/proc/asound/cards").ok()?;
    let line = cards.lines().find(|l| l.contains(CARD))?;
    Some(line.split_once('[')?.1.split_once(']')?.0.trim().into())
}

fn present() -> bool {
    #[cfg(target_os = "linux")]
    return card_id().is_some();
    #[cfg(not(target_os = "linux"))]
    false
}

fn find_card(host: &cpal::Host) -> Result<Option<cpal::Device>, &'static str> {
    #[cfg(target_os = "linux")]
    let ours = {
        let Some(id) = card_id() else { return Ok(None) };
        let name = format!("front:CARD={id},");
        move |n: &str| n.starts_with(&name)
    };
    #[cfg(not(target_os = "linux"))]
    let ours = |n: &str| n.contains(CARD);
    let mut all = host
        .input_devices()
        .map_err(|_| "The computer has no sound input")?;
    Ok(all.find(|d| d.name().is_ok_and(|n| ours(&n))))
}

/// The Yamaha sends back what it gets over USB: played through it, its own sound would go round
/// and round.
fn output_is_keyboard(host: &cpal::Host) -> bool {
    let is = |n: &str| n.replace('_', " ").contains(CARD);
    #[cfg(target_os = "linux")]
    if let Ok(o) = std::process::Command::new("pactl")
        .arg("get-default-sink")
        .output()
    {
        if is(&String::from_utf8_lossy(&o.stdout)) {
            return true;
        }
    }
    host.default_output_device()
        .and_then(|d| d.name().ok())
        .is_some_and(|n| is(&n))
}

/// Before the desktop, after the sound server. Once per thread, from its first callback.
fn promote() {
    #[cfg(target_os = "linux")]
    // SAFETY: plain libc calls about the calling thread.
    unsafe {
        let param = libc::sched_param { sched_priority: 70 };
        let policy = libc::SCHED_FIFO | libc::SCHED_RESET_ON_FORK;
        if libc::pthread_setschedparam(libc::pthread_self(), policy, &param) != 0 {
            let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
            libc::setpriority(libc::PRIO_PROCESS, tid, -11);
        }
    }
}

/// Where captured frames go.
struct Sink {
    ring: Option<rtrb::Producer<Frame>>,
    file: Option<rtrb::Producer<Frame>>,
    shared: Arc<Shared>,
    promoted: bool,
}

fn input<T: SizedSample>(
    dev: &cpal::Device,
    c: &cpal::StreamConfig,
    mut sink: Sink,
    tx: Sender<Cmd>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    f32: FromSample<T>,
{
    let channels = c.channels.max(1) as usize;
    dev.build_input_stream(
        c,
        move |data: &[T], _| {
            if !std::mem::replace(&mut sink.promoted, true) {
                promote();
            }
            for f in data.chunks_exact(channels) {
                let l = f[0].to_sample::<f32>();
                let frame = [l, f.get(1).map_or(l, |r| r.to_sample::<f32>())];
                if let Some(r) = &mut sink.ring {
                    let _ = r.push(frame);
                }
                if let Some(r) = &mut sink.file {
                    if r.push(frame).is_err() {
                        sink.shared.dropped.fetch_add(1, Relaxed);
                    }
                }
            }
        },
        move |_| {
            let _ = tx.send(Cmd::Lost);
        },
        None,
    )
}

fn output<T: SizedSample + FromSample<f32>>(
    dev: &cpal::Device,
    c: &cpal::StreamConfig,
    mut flow: Flow,
    tx: Sender<Cmd>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let channels = c.channels as usize;
    let mut promoted = false;
    dev.build_output_stream(
        c,
        move |data: &mut [T], _| {
            if !std::mem::replace(&mut promoted, true) {
                promote();
            }
            flow.begin(data.len() / channels);
            for f in data.chunks_mut(channels) {
                let [l, r] = flow.next();
                match f {
                    [one] => *one = T::from_sample(0.5 * (l + r)),
                    [a, b, rest @ ..] => {
                        *a = T::from_sample(l);
                        *b = T::from_sample(r);
                        rest.fill(T::from_sample(0f32));
                    }
                    [] => {}
                }
            }
            flow.end();
        },
        move |_| {
            let _ = tx.send(Cmd::Lost);
        },
        None,
    )
}

/// From the keyboard's clock to the clock of the headphones. Two cards never run equally fast:
/// passed on one to one, the reserve would run dry or over about every minute, with a click.
/// So it is read a few millionths faster or slower, as much as keeps the reserve in place.
struct Flow {
    ring: rtrb::Consumer<Frame>,
    shared: Arc<Shared>,
    kernel: Vec<[f32; TAPS]>,
    /// the last frames, written twice so that they can always be read in one piece
    past: [Frame; 2 * TAPS],
    at: usize,
    frac: f64,
    pull: f64,
    sum: f64,
    off: f64,
    target: usize,
    primed: bool,
    /// lowest reserve and frames seen in this half second
    low: usize,
    seen: usize,
    loudest: f32,
    /// frames since the reserve last ran dry
    calm: usize,
    level: f32,
    gain: f32,
}

impl Flow {
    fn new(ring: rtrb::Consumer<Frame>, shared: Arc<Shared>) -> Flow {
        let kernel = (0..=PHASES).map(|p| {
            let t = p as f64 / PHASES as f64;
            let h: [f64; TAPS] = std::array::from_fn(|i| {
                let d = i as f64 - (HALF - 1) as f64 - t;
                let sinc = if d.abs() < 1e-9 {
                    1.0
                } else {
                    (PI * d).sin() / (PI * d)
                };
                // Blackman-Harris
                let w = PI * (d / HALF as f64).clamp(-1.0, 1.0);
                let window = 0.35875
                    + 0.48829 * w.cos()
                    + 0.14128 * (2.0 * w).cos()
                    + 0.01168 * (3.0 * w).cos();
                sinc * window
            });
            let all: f64 = h.iter().sum();
            h.map(|x| (x / all) as f32)
        });
        let gain = f32::from_bits(shared.gain.load(Relaxed));
        Flow {
            ring,
            shared,
            kernel: kernel.collect(),
            past: [[0.0; 2]; 2 * TAPS],
            at: 0,
            frac: 0.0,
            pull: 0.0,
            sum: 0.0,
            off: 0.0,
            target: RESERVE.0,
            primed: false,
            low: usize::MAX,
            seen: 0,
            loudest: 0.0,
            calm: 0,
            level: 0.0,
            gain,
        }
    }

    fn begin(&mut self, n: usize) {
        let has = self.ring.slots();
        // one more than the speed can ask for
        if !self.primed && has >= self.target + n + 2 {
            self.primed = true;
            // whatever piled up while nobody read
            self.skip(has - self.target - n - 2);
            (self.low, self.seen, self.off) = (usize::MAX, 0, 0.0);
        } else if self.primed && has < n + 2 {
            self.primed = false;
            // twice within ten seconds: this computer needs a bigger reserve
            if self.calm < 10 * RATE as usize {
                self.target = (self.target * 3 / 2).min(RESERVE.1);
            }
            self.calm = 0;
        }
        self.calm = self.calm.saturating_add(n);
        self.seen += n;
    }

    fn skip(&mut self, n: usize) {
        if let Ok(c) = self.ring.read_chunk(n) {
            c.commit_all();
        }
    }

    fn next(&mut self) -> Frame {
        const UP: f32 = 1.0 / (0.02 * RATE as f32);
        let live = self.primed && !self.shared.leave.load(Relaxed);
        self.level = if live {
            (self.level + UP).min(1.0)
        } else {
            (self.level - 4.0 * UP).max(0.0)
        };
        if !self.primed && self.level <= 0.0 {
            // what comes now is saved up
            return [0.0; 2];
        }
        self.frac += 1.0 + self.pull;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            // dry: the last frames fade to nothing
            let f = match self.ring.pop() {
                Ok(f) => f,
                Err(_) => self.past[self.at + TAPS - 1].map(|x| x * 0.98),
            };
            self.past[self.at] = f;
            self.past[self.at + TAPS] = f;
            self.at = (self.at + 1) % TAPS;
            self.loudest = self.loudest.max(f[0].abs()).max(f[1].abs());
        }
        let t = self.frac as f32 * PHASES as f32;
        let k = (t as usize).min(PHASES - 1);
        let t = t - k as f32;
        let (a, b) = (&self.kernel[k], &self.kernel[k + 1]);
        let mut y = [0f32; 2];
        for ((x, a), b) in self.past[self.at..self.at + TAPS].iter().zip(a).zip(b) {
            let h = a + t * (b - a);
            y[0] += x[0] * h;
            y[1] += x[1] * h;
        }
        let want = f32::from_bits(self.shared.gain.load(Relaxed));
        self.gain += (want - self.gain) * 0.002;
        let g = self.gain * self.level * self.level * (3.0 - 2.0 * self.level);
        y.map(|x| limit(x * g))
    }

    fn end(&mut self) {
        let left = self.ring.slots();
        self.shared.reserve.store(left, Relaxed);
        if self.level <= 0.0 && self.shared.leave.load(Relaxed) {
            self.shared.left.store(true, Relaxed);
        }
        if !self.primed {
            return;
        }
        self.low = self.low.min(left);
        if self.seen < RATE as usize / 2 {
            return;
        }
        let target = self.target as f64;
        if self.loudest < QUIET && self.low > 2 * self.target {
            // the sound server pushed a lot at once: nobody hears it go
            self.skip(self.low - self.target);
            (self.sum, self.off) = (0.0, 0.0);
        } else {
            let off = (self.low as f64 - target).clamp(-2.0 * target, 4.0 * target);
            self.off += 0.5 * (off - self.off);
            let limit = MAX_PULL * RATE as f64;
            self.sum = (self.sum + 0.5 * 0.0025 * self.off).clamp(-limit, limit);
            self.pull = (0.1 * self.off + self.sum).clamp(-limit, limit) / RATE as f64;
        }
        (self.low, self.seen, self.loudest) = (usize::MAX, 0, 0.0);
    }
}

/// Untouched up to 0.8, then ever flatter: louder than the card can play is not torn.
fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        return x;
    }
    (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<Shared> {
        Desk::new(channel().0, Box::new(|_| {})).shared
    }

    /// Plays a sine captured by a card `ppm` faster than the output, in uneven bursts. Returns
    /// what came out and how often the reserve ran dry after the start.
    fn run(ppm: f64, seconds: usize) -> (Vec<f32>, usize, usize) {
        let (mut tx, rx) = rtrb::RingBuffer::new(RATE as usize / 2);
        let s = shared();
        let mut f = Flow::new(rx, s.clone());
        let (mut made, mut due) = (0usize, 0f64);
        let (mut out, mut dry) = (vec![], 0);
        let mut was = false;
        for _ in 0..seconds * RATE as usize / 256 {
            due += 256.0 * (1.0 + ppm * 1e-6);
            while made + 128 <= due as usize {
                for _ in 0..128 {
                    let x = (made as f64 * 2.0 * PI * 1000.0 / RATE as f64).sin() as f32 * 0.5;
                    let _ = tx.push([x, -x]);
                    made += 1;
                }
            }
            f.begin(256);
            dry += (was && !f.primed) as usize;
            was = f.primed;
            for _ in 0..256 {
                let y = f.next();
                assert_eq!(y[0], -y[1]);
                out.push(y[0]);
            }
            f.end();
        }
        (out, dry, s.reserve.load(Relaxed))
    }

    #[test]
    fn two_clocks_never_run_the_reserve_dry_and_the_tone_stays_clean() {
        for ppm in [-300.0, 0.0, 300.0] {
            let (out, dry, left) = run(ppm, 60);
            assert_eq!(dry, 0, "{ppm}");
            assert!((100..700).contains(&left), "{ppm}: {left}");
            // the last second: a pure sine obeys x[n+1] + x[n-1] = 2 cos(w) x[n]
            let end = &out[out.len() - RATE as usize..];
            let w = 2.0 * PI * 1000.0 / RATE as f64 * (1.0 + ppm * 1e-6);
            let c = 2.0 * w.cos() as f32;
            let worst = end
                .windows(3)
                .map(|x| (x[0] + x[2] - c * x[1]).abs())
                .fold(0.0, f32::max);
            assert!(worst < 1e-4, "{ppm}: {worst}");
        }
    }

    #[test]
    fn a_dry_reserve_fades_and_comes_back() {
        let (mut tx, rx) = rtrb::RingBuffer::new(RATE as usize);
        let mut f = Flow::new(rx, shared());
        let play = |f: &mut Flow| -> Vec<f32> {
            f.begin(256);
            let y = (0..256).map(|_| f.next()[0]).collect();
            f.end();
            y
        };
        (0..4096).for_each(|_| tx.push([0.5; 2]).unwrap());
        let mut all = vec![];
        for _ in 0..40 {
            all.extend(play(&mut f));
        }
        assert!(!f.primed && all.last().unwrap().abs() < 1e-3);
        (0..1024).for_each(|_| tx.push([0.5; 2]).unwrap());
        for _ in 0..8 {
            (0..256).for_each(|_| tx.push([0.5; 2]).unwrap());
            all.extend(play(&mut f));
        }
        assert!((all.last().unwrap() - 0.5).abs() < 0.01);
        let step = all.windows(2).map(|w| (w[1] - w[0]).abs());
        assert!(step.fold(0.0, f32::max) < 0.02);
    }

    #[test]
    fn loud_is_bent_not_torn() {
        assert_eq!(limit(0.5), 0.5);
        let v: Vec<f32> = (0..400).map(|i| limit(i as f32 / 100.0)).collect();
        assert!(v.windows(2).all(|w| w[0] <= w[1]) && v[399] <= 1.0);
    }

    /// Ten seconds of whatever is being played, to a file only: nothing is heard twice.
    #[test]
    #[ignore = "needs the keyboard, and somebody to play it"]
    fn a_real_recording() {
        let (tx, rx) = channel();
        let a = Audio::start(move |e| drop(tx.send(e)));
        let path = std::env::temp_dir().join(format!("haze-keys-r{}.wav", std::process::id()));
        a.send(Cmd::Record(Some(path.clone())));
        std::thread::sleep(Duration::from_secs(10));
        a.send(Cmd::Record(None));
        let e = rx.recv_timeout(Duration::from_secs(5));
        assert_eq!(e, Ok(Event::Recorded(path.clone(), 0)));
        let mut wav = hound::WavReader::open(&path).unwrap();
        let samples = wav.samples::<i16>().map(|s| s.unwrap());
        let peak = samples.map(i16::unsigned_abs).max();
        println!("peak {peak:?} of 32767");
        std::fs::remove_file(path).unwrap();
        assert!(peak > Some(100), "nobody played");
    }

    /// `cargo test -p haze-keys -- --ignored --nocapture the_real_sound`: listens for 20 s to
    /// whatever the keyboard plays, records it next to that. Plays nothing by itself.
    #[test]
    #[ignore = "needs the keyboard"]
    fn the_real_sound() {
        let (tx, rx) = channel();
        let a = Audio::start(move |e| drop(tx.send(e)));
        let path = std::env::temp_dir().join(format!("haze-keys-{}.wav", std::process::id()));
        a.send(Cmd::Listen(true));
        let e = rx.recv_timeout(Duration::from_secs(5));
        assert!(matches!(e, Ok(Event::Listening(_))), "{e:?}");
        println!("{e:?}");
        a.send(Cmd::Record(Some(path.clone())));
        std::thread::sleep(Duration::from_secs(20));
        a.send(Cmd::Record(None));
        let e = rx.iter().find(|e| !matches!(e, Event::Listening(_)));
        assert_eq!(e, Some(Event::Recorded(path.clone(), 0)));
        let mut wav = hound::WavReader::open(&path).unwrap();
        let seconds = wav.duration() as f64 / RATE as f64;
        let peak = wav
            .samples::<i16>()
            .map(|s| s.unwrap().unsigned_abs())
            .max();
        println!("{seconds:.2} s, peak {peak:?}");
        assert!((19.5..20.5).contains(&seconds));
        std::fs::remove_file(path).unwrap();
    }
}
