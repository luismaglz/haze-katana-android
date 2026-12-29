//! Userspace USB isochronous audio output driver for Android (`usbdevfs`).
//!
//! BOSS Katana amplifiers expose vendor-specific (`class 0xFF`) USB audio interfaces that
//! stock Android kernels often do not bind to the system USB audio driver. On Android,
//! `KatanaUsbAudioBridge` claims the Katana's isochronous OUT interface via `UsbManager`,
//! switches to its streaming alternate setting, and passes the raw `usbdevfs` file descriptor
//! and raw USB descriptors here. This module parses the descriptors and streams stereo PCM
//! directly via `USBDEVFS_SUBMITURB` / `USBDEVFS_REAPURBNDELAY`.

/// Synthetic output device ID exposed by `list_devices(false)` on Android when a Katana
/// USB audio interface is attached.
pub const KATANA_USB_OUTPUT_ID: &str = "katana-usb";

/// Parsed PCM streaming format for a USB isochronous OUT audio endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: usize,
    /// Bytes per channel sample (`2` = S16_LE, `3` = S24_3LE, `4` = S32_LE).
    pub subframe_bytes: usize,
    /// Isochronous packets per second (`1000` for 1 ms, `8000` for 125 µs HS microframes, etc.).
    pub packets_per_sec: u32,
    pub max_packet_size: usize,
}

impl AudioFormat {
    pub fn frame_bytes(&self) -> usize {
        self.channels * self.subframe_bytes
    }

    pub fn max_frames_per_packet(&self) -> usize {
        let fb = self.frame_bytes().max(1);
        (self.max_packet_size / fb).max(1)
    }
}

/// Parse USB configuration descriptors for `(iface_id, alt_setting, ep_addr)` to determine the
/// sample rate, channel count, sample width, and packet rate. Falls back cleanly to standard
/// BOSS Katana MkII defaults (44.1 kHz, S32_LE, 2 or 4 channels inferred from `max_packet_size`)
/// when vendor-specific descriptors omit UAC FORMAT_TYPE_I.
pub fn parse_audio_format(
    raw: &[u8],
    iface_id: u8,
    alt_setting: u8,
    ep_addr: u8,
    max_packet_size: usize,
    is_high_speed: Option<bool>,
) -> AudioFormat {
    let mut in_target_alt = false;
    let mut parsed_rate: Option<u32> = None;
    let mut parsed_channels: Option<usize> = None;
    let mut parsed_subframe: Option<usize> = None;
    let mut parsed_interval: Option<u8> = None;

    let mut pos = 0;
    while pos + 2 <= raw.len() {
        let len = raw[pos] as usize;
        if len < 2 || pos + len > raw.len() {
            break;
        }
        let d = &raw[pos..pos + len];
        let dtype = d[1];
        match dtype {
            // USB Interface descriptor
            0x04 if len >= 4 => {
                in_target_alt = d[2] == iface_id && d[3] == alt_setting;
            }
            // Class-specific Interface descriptor (UAC1 / Roland FORMAT_TYPE_I)
            0x24 if in_target_alt && len >= 6 && d[2] == 0x02 && d[3] == 0x01 => {
                if len >= 11 {
                    // UAC1 FORMAT_TYPE_I
                    let ch = d[4] as usize;
                    let sub = d[5] as usize;
                    if (1..=16).contains(&ch) {
                        parsed_channels = Some(ch);
                    }
                    if matches!(sub, 2 | 3 | 4) {
                        parsed_subframe = Some(sub);
                    }
                    let freq_type = d[7] as usize;
                    if freq_type == 0 && len >= 14 {
                        let min_r = u32::from_le_bytes([d[8], d[9], d[10], 0]);
                        let max_r = u32::from_le_bytes([d[11], d[12], d[13], 0]);
                        if (min_r..=max_r).contains(&44_100) {
                            parsed_rate = Some(44_100);
                        } else if (min_r..=max_r).contains(&48_000) {
                            parsed_rate = Some(48_000);
                        } else if min_r >= 8_000 {
                            parsed_rate = Some(min_r);
                        }
                    } else if freq_type >= 1 {
                        let mut rates = Vec::new();
                        for i in 0..freq_type {
                            let o = 8 + i * 3;
                            if o + 3 <= len {
                                let r = u32::from_le_bytes([d[o], d[o + 1], d[o + 2], 0]);
                                if (8_000..=192_000).contains(&r) {
                                    rates.push(r);
                                }
                            }
                        }
                        if rates.contains(&44_100) {
                            parsed_rate = Some(44_100);
                        } else if rates.contains(&48_000) {
                            parsed_rate = Some(48_000);
                        } else if let Some(&first) = rates.first() {
                            parsed_rate = Some(first);
                        }
                    }
                } else if len == 6 {
                    // UAC2 FORMAT_TYPE_I: d[4] = bSubslotSize
                    let sub = d[4] as usize;
                    if matches!(sub, 2 | 3 | 4) {
                        parsed_subframe = Some(sub);
                    }
                }
            }
            // USB Endpoint descriptor
            0x05 if in_target_alt && len >= 7 && d[2] == ep_addr => {
                parsed_interval = Some(d[6]);
            }
            _ => {}
        }
        pos += len;
    }

    let sample_rate = parsed_rate.unwrap_or(44_100);
    let subframe_bytes = parsed_subframe.unwrap_or(4);
    let channels = parsed_channels.unwrap_or_else(|| {
        // Katana MkII vendor-specific audio: 4-ch S32_LE (PRIMARY L/R + SECONDARY L/R)
        // at 44.1 kHz needs 45*16 = 720 B/ms (FS/1ms) or 6*16 = 96 B/125us (HS).
        let frames_1ms = sample_rate.div_ceil(1000) as usize;
        if max_packet_size >= frames_1ms * 4 * subframe_bytes {
            4
        } else if max_packet_size >= frames_1ms * 2 * subframe_bytes {
            2
        } else if max_packet_size >= sample_rate.div_ceil(8000) as usize * 4 * subframe_bytes {
            4
        } else {
            2
        }
    });

    let frame_bytes = channels * subframe_bytes;
    let packets_per_sec = infer_packets_per_sec(
        sample_rate,
        frame_bytes,
        max_packet_size,
        parsed_interval,
        is_high_speed,
    );

    AudioFormat {
        sample_rate,
        channels,
        subframe_bytes,
        packets_per_sec,
        max_packet_size,
    }
}

fn infer_packets_per_sec(
    sample_rate: u32,
    frame_bytes: usize,
    max_packet_size: usize,
    b_interval: Option<u8>,
    is_high_speed: Option<bool>,
) -> u32 {
    let iv = b_interval.unwrap_or(1).clamp(1, 4);
    match is_high_speed {
        // High/Super-Speed USB: microframe = 125 µs (8000 / 2^(bInterval - 1) pkts/sec)
        Some(true) => return 8000u32 >> (iv - 1),
        // Full-Speed USB: frame = 1 ms (1000 / 2^(bInterval - 1) pkts/sec)
        Some(false) => return 1000u32 >> (iv - 1),
        None => {}
    }

    let fits = |pps: u32| -> bool {
        let max_frames = sample_rate.div_ceil(pps) as usize;
        max_frames * frame_bytes <= max_packet_size
    };

    // High-Speed microframe interval: 8000 / 2^(bInterval - 1) for bInterval in 1..=4
    if let Some(iv) = b_interval {
        if (1..=4).contains(&iv) {
            let hs_pps = 8000u32 >> (iv - 1);
            if !fits(1000) && fits(hs_pps) {
                return hs_pps;
            }
        }
    }

    if fits(1000) {
        return 1000;
    }
    for pps in [2000, 4000, 8000] {
        if fits(pps) {
            return pps;
        }
    }
    1000
}

/// Exact fractional frame-count pacer (e.g. 44/45 frames per 1 ms packet at 44.1 kHz,
/// or 5/6 frames per 125 µs microframe at 44.1 kHz).
pub struct PacketPacer {
    rate: u32,
    packets_per_sec: u32,
    rem: u32,
    max_frames: usize,
}

impl PacketPacer {
    pub fn new(fmt: &AudioFormat) -> Self {
        Self {
            rate: fmt.sample_rate,
            packets_per_sec: fmt.packets_per_sec.max(1),
            rem: 0,
            max_frames: fmt.max_frames_per_packet(),
        }
    }

    pub fn next_frames(&mut self) -> usize {
        let total = self.rate + self.rem;
        let frames = (total / self.packets_per_sec) as usize;
        self.rem = total % self.packets_per_sec;
        frames.min(self.max_frames)
    }
}

/// Pack stereo f32 frames into little-endian multi-channel PCM.
/// Channels 0 and 1 carry Left and Right (PRIMARY L/R → Katana PHONES/REC OUT);
/// any additional channels (e.g. Katana SECONDARY 3/4) are zeroed.
pub fn pack_stereo_pcm(
    l: &[f32],
    r: &[f32],
    channels: usize,
    subframe_bytes: usize,
    out: &mut [u8],
) -> usize {
    let frames = l.len().min(r.len());
    let frame_bytes = channels * subframe_bytes;
    let mut off = 0;
    for i in 0..frames {
        if off + frame_bytes > out.len() {
            break;
        }
        let samples = [l[i].clamp(-1.0, 1.0), r[i].clamp(-1.0, 1.0)];
        for ch in 0..channels {
            let v = if ch < 2 { samples[ch] } else { 0.0 };
            match subframe_bytes {
                4 => {
                    let s = (v as f64 * 2_147_483_647.0).round() as i32;
                    out[off..off + 4].copy_from_slice(&s.to_le_bytes());
                }
                3 => {
                    let s = (v as f64 * 8_388_607.0).round() as i32;
                    let b = s.to_le_bytes();
                    out[off..off + 3].copy_from_slice(&b[..3]);
                }
                2 => {
                    let s = (v as f64 * 32_767.0).round() as i16;
                    out[off..off + 2].copy_from_slice(&s.to_le_bytes());
                }
                _ => {
                    for b in &mut out[off..off + subframe_bytes] {
                        *b = 0;
                    }
                }
            }
            off += subframe_bytes;
        }
    }
    off
}

#[cfg(target_os = "android")]
mod android_impl {
    use super::*;
    use crate::chain::Chain;
    use crate::io::{Jitter, Quit, Ramp};
    use crate::params::Meters;
    use jni::objects::{JByteArray, JIntArray, JObject, JString};
    use jni::JavaVM;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, RwLock};
    use std::thread::JoinHandle;
    use std::time::Instant;

    const NUM_URBS: usize = 4;
    const MAX_PKTS_PER_URB: usize = 32;

    const USBDEVFS_URB_TYPE_ISO: u8 = 0;
    const USBDEVFS_URB_ISO_ASAP: u32 = 0x02;

    #[cfg(target_pointer_width = "64")]
    const USBDEVFS_SUBMITURB: libc::c_int = 0x8038_550a_u32 as libc::c_int;
    #[cfg(target_pointer_width = "32")]
    const USBDEVFS_SUBMITURB: libc::c_int = 0x802c_550a_u32 as libc::c_int;

    const USBDEVFS_DISCARDURB: libc::c_int = 0x0000_550b;
    const USBDEVFS_GET_SPEED: libc::c_int = 0x0000_551f;
    const USB_SPEED_FULL: libc::c_int = 2;
    const USB_SPEED_HIGH: libc::c_int = 3;

    #[cfg(target_pointer_width = "64")]
    const USBDEVFS_REAPURBNDELAY: libc::c_int = 0x4008_550d_u32 as libc::c_int;
    #[cfg(target_pointer_width = "32")]
    const USBDEVFS_REAPURBNDELAY: libc::c_int = 0x4004_550d_u32 as libc::c_int;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct UsbDevFsIsoPacketDesc {
        length: u32,
        actual_length: u32,
        status: u32,
    }

    #[repr(C)]
    struct UsbDevFsUrb {
        typ: u8,
        endpoint: u8,
        status: i32,
        flags: u32,
        buffer: *mut c_void,
        buffer_length: i32,
        actual_length: i32,
        start_frame: i32,
        number_of_packets: i32,
        error_count: i32,
        signr: u32,
        usercontext: *mut c_void,
        iso_frame_desc: [UsbDevFsIsoPacketDesc; MAX_PKTS_PER_URB],
    }

    #[derive(Clone, Copy)]
    struct ActivityHandle {
        vm: *mut c_void,
        activity: *mut c_void,
    }

    unsafe impl Send for ActivityHandle {}
    unsafe impl Sync for ActivityHandle {}

    static ACTIVITY: RwLock<Option<ActivityHandle>> = RwLock::new(None);

    pub fn init_android_activity(vm: *mut c_void, activity: *mut c_void) {
        if let Ok(mut guard) = ACTIVITY.write() {
            *guard = Some(ActivityHandle { vm, activity });
        }
    }

    fn with_activity<T>(
        f: impl FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> Option<T>,
    ) -> Option<T> {
        let handle = (*ACTIVITY.read().ok()?)?;
        let vm = unsafe { JavaVM::from_raw(handle.vm.cast()) }.ok()?;
        let mut env = vm.attach_current_thread().ok()?;
        let activity = unsafe { JObject::from_raw(handle.activity.cast()) };
        let res = f(&mut env, &activity);
        std::mem::forget(activity);
        res
    }

    pub fn detect_device_label() -> Option<String> {
        with_activity(|env, activity| {
            let val = env
                .call_method(
                    activity,
                    "detectKatanaUsbAudio",
                    "()Ljava/lang/String;",
                    &[],
                )
                .ok()?
                .l()
                .ok()?;
            if val.is_null() {
                return None;
            }
            let jstr = JString::from(val);
            env.get_string(&jstr).ok().map(Into::into)
        })
    }

    pub(crate) struct OpenedUsb {
        fd: i32,
        iface_id: u8,
        alt_setting: u8,
        ep_out: u8,
        max_packet_size: usize,
        raw_descriptors: Vec<u8>,
        armed: bool,
    }

    impl Drop for OpenedUsb {
        fn drop(&mut self) {
            if self.armed {
                close_usb_audio();
            }
        }
    }

    fn open_usb_audio() -> Result<OpenedUsb, String> {
        let info = with_activity(|env, activity| {
            let arr = env
                .call_method(activity, "openKatanaUsbAudio", "()[I", &[])
                .ok()?
                .l()
                .ok()?;
            if arr.is_null() {
                return None;
            }
            let jarr = JIntArray::from(arr);
            let mut vals = [0i32; 5];
            env.get_int_array_region(&jarr, 0, &mut vals).ok()?;
            Some(vals)
        })
        .ok_or_else(|| {
            "KATANA USB audio unavailable (plug in Katana and grant USB permission)".to_string()
        })?;

        let raw_descriptors = with_activity(|env, activity| {
            let arr = env
                .call_method(activity, "getKatanaUsbRawDescriptors", "()[B", &[])
                .ok()?
                .l()
                .ok()?;
            if arr.is_null() {
                return None;
            }
            let jarr = JByteArray::from(arr);
            env.convert_byte_array(&jarr).ok()
        })
        .unwrap_or_default();

        Ok(OpenedUsb {
            fd: info[0],
            iface_id: info[1] as u8,
            alt_setting: info[2] as u8,
            ep_out: info[3] as u8,
            max_packet_size: info[4].max(64) as usize,
            raw_descriptors,
            armed: true,
        })
    }

    fn close_usb_audio() {
        let _ = with_activity(|env, activity| {
            let _ = env.call_method(activity, "closeKatanaUsbAudio", "()V", &[]);
            Some(())
        });
    }

    pub(crate) struct UsbAudioStream {
        stop: Arc<AtomicBool>,
        alive: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl UsbAudioStream {
        pub(crate) fn is_alive(&self) -> bool {
            self.alive.load(Ordering::Relaxed)
        }
    }

    impl Drop for UsbAudioStream {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(h) = self.thread.take() {
                let _ = h.join();
            }
        }
    }

    pub(crate) struct OpenedStreamInfo {
        pub output_name: String,
        pub rate: u32,
        pub buffer_frames: u32,
    }

    pub(crate) fn open_stream_and_format() -> Result<(OpenedUsb, AudioFormat, String), String> {
        let label = detect_device_label().unwrap_or_else(|| "KATANA (USB Audio)".to_string());
        let usb = open_usb_audio()?;
        let speed = unsafe { libc::ioctl(usb.fd, USBDEVFS_GET_SPEED) };
        let is_high_speed = if speed >= USB_SPEED_HIGH {
            Some(true)
        } else if speed == USB_SPEED_FULL {
            Some(false)
        } else {
            None
        };
        let fmt = parse_audio_format(
            &usb.raw_descriptors,
            usb.iface_id,
            usb.alt_setting,
            usb.ep_out,
            usb.max_packet_size,
            is_high_speed,
        );
        Ok((usb, fmt, label))
    }

    pub(crate) fn start_stream_with_opened(
        mut usb: OpenedUsb,
        fmt: AudioFormat,
        label: String,
        mut chain: Chain,
        mut ring: Jitter,
        meters: Arc<Meters>,
        quit: Arc<Quit>,
    ) -> Result<(UsbAudioStream, OpenedStreamInfo), String> {
        let pkts_per_urb: usize = if fmt.packets_per_sec >= 4000 { 32 } else { 8 };
        let frames_per_urb = ((fmt.sample_rate as usize * pkts_per_urb)
            / fmt.packets_per_sec.max(1) as usize)
            .max(1);
        let buffer_frames = (frames_per_urb * NUM_URBS) as u32;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let alive = Arc::new(AtomicBool::new(true));
        let alive_bg = alive.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);

        let fd = usb.fd;
        let ep_out = usb.ep_out;
        let rate = fmt.sample_rate;

        let handle = std::thread::Builder::new()
            .name("katana-usb-audio".into())
            .spawn(move || {
                // Raise thread priority on Android so USB ISO URBs don't underrun.
                unsafe {
                    let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
                    if libc::setpriority(libc::PRIO_PROCESS, tid, -11) == 0 {
                        meters.rt.fetch_or(4, Ordering::Relaxed);
                    }
                }

                let max_frames_urb = fmt.max_frames_per_packet() * pkts_per_urb;
                let max_bytes_urb = fmt.max_packet_size * pkts_per_urb;

                let mut inp = vec![0.0f32; max_frames_urb];
                let mut l = vec![0.0f32; max_frames_urb];
                let mut r = vec![0.0f32; max_frames_urb];
                let fs = chain.fs;
                let mut ramp = Ramp::new(fs, quit);
                let mut pacer = PacketPacer::new(&fmt);

                let mut buffers: Vec<Box<[u8]>> = (0..NUM_URBS)
                    .map(|_| vec![0u8; max_bytes_urb].into_boxed_slice())
                    .collect();
                let mut urbs: Vec<Box<UsbDevFsUrb>> = (0..NUM_URBS)
                    .map(|idx| {
                        Box::new(UsbDevFsUrb {
                            typ: USBDEVFS_URB_TYPE_ISO,
                            endpoint: ep_out,
                            status: 0,
                            flags: USBDEVFS_URB_ISO_ASAP,
                            buffer: buffers[idx].as_mut_ptr().cast(),
                            buffer_length: max_bytes_urb as i32,
                            actual_length: 0,
                            start_frame: 0,
                            number_of_packets: pkts_per_urb as i32,
                            error_count: 0,
                            signr: 0,
                            usercontext: idx as *mut c_void,
                            iso_frame_desc: [UsbDevFsIsoPacketDesc::default(); MAX_PKTS_PER_URB],
                        })
                    })
                    .collect();
                let mut in_flight = [false; NUM_URBS];

                let fill_urb = |urb: &mut UsbDevFsUrb,
                                buf: &mut [u8],
                                chain: &mut Chain,
                                ring: &mut Jitter,
                                ramp: &mut Ramp,
                                pacer: &mut PacketPacer,
                                inp: &mut [f32],
                                l: &mut [f32],
                                r: &mut [f32]| {
                    let t0 = Instant::now();
                    let mut pkt_frames = [0usize; MAX_PKTS_PER_URB];
                    let mut total_frames = 0usize;
                    for p in 0..pkts_per_urb {
                        let f = pacer.next_frames();
                        pkt_frames[p] = f;
                        total_frames += f;
                    }
                    ring.read(&mut inp[..total_frames], &meters);
                    chain.process(
                        &inp[..total_frames],
                        &mut l[..total_frames],
                        &mut r[..total_frames],
                    );
                    ramp.apply(&mut l[..total_frames], &mut r[..total_frames]);

                    let mut frame_off = 0usize;
                    let mut byte_off = 0usize;
                    for p in 0..pkts_per_urb {
                        let f = pkt_frames[p];
                        let written = pack_stereo_pcm(
                            &l[frame_off..frame_off + f],
                            &r[frame_off..frame_off + f],
                            fmt.channels,
                            fmt.subframe_bytes,
                            &mut buf[byte_off..],
                        );
                        urb.iso_frame_desc[p] = UsbDevFsIsoPacketDesc {
                            length: written as u32,
                            actual_length: 0,
                            status: 0,
                        };
                        frame_off += f;
                        byte_off += written;
                    }
                    urb.buffer_length = byte_off as i32;
                    urb.number_of_packets = pkts_per_urb as i32;
                    urb.status = 0;
                    urb.error_count = 0;

                    let load = t0.elapsed().as_secs_f32() / (total_frames as f32 / fs);
                    meters.load.store(load.to_bits(), Ordering::Relaxed);
                    if load > 1.0 {
                        meters.xruns.fetch_add(1, Ordering::Relaxed);
                    }
                };

                // Initial URB submission
                let mut fatal = false;
                let mut init_err: Option<String> = None;
                for i in 0..NUM_URBS {
                    fill_urb(
                        &mut urbs[i],
                        &mut buffers[i],
                        &mut chain,
                        &mut ring,
                        &mut ramp,
                        &mut pacer,
                        &mut inp,
                        &mut l,
                        &mut r,
                    );
                    let rc = unsafe {
                        libc::ioctl(fd, USBDEVFS_SUBMITURB, (&mut *urbs[i]) as *mut UsbDevFsUrb)
                    };
                    if rc < 0 {
                        let err = std::io::Error::last_os_error();
                        meters.xruns.fetch_add(1, Ordering::Relaxed);
                        init_err = Some(format!("USB audio URB submit failed: {err}"));
                        fatal = true;
                        break;
                    }
                    in_flight[i] = true;
                }
                let _ = ready_tx.send(match init_err {
                    Some(e) => Err(e),
                    None => Ok(()),
                });

                // Main reap & resubmit loop
                while !fatal && !stop_bg.load(Ordering::Relaxed) {
                    let mut pfd = libc::pollfd {
                        fd,
                        events: libc::POLLOUT,
                        revents: 0,
                    };
                    let prc = unsafe { libc::poll(&mut pfd, 1, 20) };
                    if prc < 0 {
                        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                        if err == libc::EINTR {
                            continue;
                        }
                        break;
                    }
                    if prc == 0 {
                        continue;
                    }
                    if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                        break;
                    }

                    loop {
                        let mut reaped: *mut UsbDevFsUrb = std::ptr::null_mut();
                        let rrc = unsafe {
                            libc::ioctl(
                                fd,
                                USBDEVFS_REAPURBNDELAY,
                                (&mut reaped) as *mut *mut UsbDevFsUrb,
                            )
                        };
                        if rrc < 0 {
                            let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                            if err == libc::EAGAIN || err == libc::EINTR {
                                break;
                            }
                            fatal = true;
                            break;
                        }
                        if reaped.is_null() {
                            break;
                        }
                        let slot = unsafe { (*reaped).usercontext as usize };
                        if slot >= NUM_URBS {
                            continue;
                        }
                        in_flight[slot] = false;
                        if stop_bg.load(Ordering::Relaxed) {
                            continue;
                        }
                        fill_urb(
                            &mut urbs[slot],
                            &mut buffers[slot],
                            &mut chain,
                            &mut ring,
                            &mut ramp,
                            &mut pacer,
                            &mut inp,
                            &mut l,
                            &mut r,
                        );
                        let src = unsafe {
                            libc::ioctl(
                                fd,
                                USBDEVFS_SUBMITURB,
                                (&mut *urbs[slot]) as *mut UsbDevFsUrb,
                            )
                        };
                        if src < 0 {
                            meters.xruns.fetch_add(1, Ordering::Relaxed);
                            fatal = true;
                            break;
                        }
                        in_flight[slot] = true;
                    }
                }

                // Discard & reap any remaining in-flight URBs before closing the fd
                for i in 0..NUM_URBS {
                    if in_flight[i] {
                        unsafe {
                            libc::ioctl(
                                fd,
                                USBDEVFS_DISCARDURB,
                                (&mut *urbs[i]) as *mut UsbDevFsUrb,
                            );
                        }
                    }
                }
                for _ in 0..NUM_URBS * 2 {
                    let mut reaped: *mut UsbDevFsUrb = std::ptr::null_mut();
                    let rrc = unsafe {
                        libc::ioctl(
                            fd,
                            USBDEVFS_REAPURBNDELAY,
                            (&mut reaped) as *mut *mut UsbDevFsUrb,
                        )
                    };
                    if rrc < 0 {
                        break;
                    }
                }

                alive_bg.store(false, Ordering::Relaxed);
                close_usb_audio();
            })
            .map_err(|e| format!("spawn katana usb audio thread: {e}"))?;

        // Thread now owns closing the USB interface on exit.
        usb.armed = false;

        match ready_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                stop.store(true, Ordering::Relaxed);
                let _ = handle.join();
                return Err(e);
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                let _ = handle.join();
                return Err("USB audio thread exited before starting".to_string());
            }
        }

        Ok((
            UsbAudioStream {
                stop,
                alive,
                thread: Some(handle),
            },
            OpenedStreamInfo {
                output_name: label,
                rate,
                buffer_frames,
            },
        ))
    }
}

#[cfg(target_os = "android")]
pub use android_impl::{detect_device_label, init_android_activity};
#[cfg(target_os = "android")]
pub(crate) use android_impl::{open_stream_and_format, start_stream_with_opened, UsbAudioStream};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uac1_format_type_i_descriptor() {
        // Minimal interface (iface=1, alt=1) + UAC1 FORMAT_TYPE_I (4ch, S32_LE, 44100 Hz) + ISOC OUT ep 0x01
        let raw: &[u8] = &[
            9, 0x04, 1, 1, 1, 0xFF, 0x02, 0x00, 0, // Interface 1, alt 1
            11, 0x24, 0x02, 0x01, 4, 4, 24, 1, 0x44, 0xAC,
            0x00, // FORMAT_TYPE_I: 4ch, 4B, 24b, 44100 Hz
            7, 0x05, 0x01, 0x05, 0x00, 0x03,
            0x01, // EP 0x01 OUT ISOC, maxPkt=768, bInterval=1
        ];
        let fmt = parse_audio_format(raw, 1, 1, 0x01, 768, Some(false));
        assert_eq!(fmt.sample_rate, 44_100);
        assert_eq!(fmt.channels, 4);
        assert_eq!(fmt.subframe_bytes, 4);
        assert_eq!(fmt.packets_per_sec, 1000);
    }

    #[test]
    fn high_speed_binterval_1_uses_microframe_pacing_even_with_large_max_packet() {
        // High-Speed endpoint with bInterval=1 and large maxPkt=1024 still runs at 8000 pkts/s
        let raw: &[u8] = &[
            9, 0x04, 1, 1, 1, 0xFF, 0x02, 0x00, 0, // Interface 1, alt 1
            11, 0x24, 0x02, 0x01, 4, 4, 24, 1, 0x44, 0xAC, 0x00, // FORMAT_TYPE_I
            7, 0x05, 0x01, 0x05, 0x00, 0x04,
            0x01, // EP 0x01 OUT ISOC, maxPkt=1024, bInterval=1
        ];
        let fmt = parse_audio_format(raw, 1, 1, 0x01, 1024, Some(true));
        assert_eq!(fmt.packets_per_sec, 8000);
    }

    #[test]
    fn infers_high_speed_microframe_pacing_from_small_max_packet() {
        // 4ch S32_LE at 44100 Hz with maxPkt=96 (fits 6 frames = 96B per 125us microframe, not 45 frames = 720B/ms)
        let raw: &[u8] = &[
            9, 0x04, 1, 1, 1, 0xFF, 0x02, 0x00, 0, 7, 0x05, 0x01, 0x05, 96, 0, 1,
        ];
        let fmt = parse_audio_format(raw, 1, 1, 0x01, 96, None);
        assert_eq!(fmt.sample_rate, 44_100);
        assert_eq!(fmt.channels, 4);
        assert_eq!(fmt.subframe_bytes, 4);
        assert_eq!(fmt.packets_per_sec, 8000);
    }

    #[test]
    fn pacer_matches_44100_hz_exactly_over_one_second() {
        let fmt_1ms = AudioFormat {
            sample_rate: 44_100,
            channels: 4,
            subframe_bytes: 4,
            packets_per_sec: 1000,
            max_packet_size: 768,
        };
        let mut p1 = PacketPacer::new(&fmt_1ms);
        let total_1ms: usize = (0..1000).map(|_| p1.next_frames()).sum();
        assert_eq!(total_1ms, 44_100);

        let fmt_hs = AudioFormat {
            sample_rate: 44_100,
            channels: 4,
            subframe_bytes: 4,
            packets_per_sec: 8000,
            max_packet_size: 96,
        };
        let mut p8 = PacketPacer::new(&fmt_hs);
        let total_hs: usize = (0..8000).map(|_| p8.next_frames()).sum();
        assert_eq!(total_hs, 44_100);
    }

    #[test]
    fn packs_stereo_into_katana_primary_channels_and_zeros_secondary() {
        let mut buf = [0xAAu8; 32];
        let n = pack_stereo_pcm(&[1.0, -1.0], &[0.0, 0.5], 4, 4, &mut buf);
        assert_eq!(n, 32);
        // Frame 0: ch0=+max, ch1=0, ch2=0, ch3=0
        assert_eq!(i32::from_le_bytes(buf[0..4].try_into().unwrap()), i32::MAX);
        assert_eq!(i32::from_le_bytes(buf[4..8].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(buf[8..12].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(buf[12..16].try_into().unwrap()), 0);
        // Frame 1: ch0=-max, ch1≈+max/2, ch2=0, ch3=0
        assert_eq!(
            i32::from_le_bytes(buf[16..20].try_into().unwrap()),
            -i32::MAX
        );
        assert!(i32::from_le_bytes(buf[20..24].try_into().unwrap()) > 1_000_000_000);
        assert_eq!(i32::from_le_bytes(buf[24..28].try_into().unwrap()), 0);
        assert_eq!(i32::from_le_bytes(buf[28..32].try_into().unwrap()), 0);
    }
}
