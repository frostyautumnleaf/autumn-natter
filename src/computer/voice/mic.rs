//! The microphone: on Linux through a program of the sound system, elsewhere through the system itself.

use super::whisper::RATE;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

/// What keeps the microphone open.
pub struct Open(#[allow(dead_code)] Box<dyn std::any::Any>);

pub fn open(to: Sender<Vec<f32>>, stop: Arc<AtomicBool>) -> Result<Open, String> {
    // A recording in place of the microphone, for trying things out.
    if let Some(file) = std::env::var_os("NATTER_VOICE_FILE") {
        let sound = super::wav(&std::fs::read(file).map_err(|e| e.to_string())?)?;
        std::thread::spawn(move || {
            for part in sound.chunks(RATE / 10).chain(std::iter::repeat_n(&[0.0; RATE / 10][..], usize::MAX)) {
                if stop.load(Ordering::Relaxed) || to.send(part.to_vec()).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        return Ok(Open(Box::new(())));
    }
    system(to, stop)
}

/// PulseAudio, PipeWire and ALSA each have a program that writes the sound to its output.
#[cfg(target_os = "linux")]
fn system(to: Sender<Vec<f32>>, stop: Arc<AtomicBool>) -> Result<Open, String> {
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    struct Recorder(Child);
    impl Drop for Recorder {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let rate = format!("--rate={RATE}");
    let ways: [(&str, Vec<&str>); 3] = [
        ("parec", vec!["--raw", &rate, "--channels=1", "--format=s16le", "--latency-msec=60", "--client-name=Autumn Natter", "--stream-name=Computer use"]),
        ("pw-record", vec!["--raw", &rate, "--channels=1", "--format=s16", "--latency=60ms", "-"]),
        ("arecord", vec!["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"]),
    ];
    let mut why = String::from("There is no program to record with. Install pulseaudio-utils, pipewire or alsa-utils.");
    for (name, args) in &ways {
        let Ok(mut child) = Command::new(name).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else { continue };
        let (Some(mut sound), Some(mut errors)) = (child.stdout.take(), child.stderr.take()) else { continue };
        let mut recorder = Recorder(child);
        // One that cannot reach its sound system says so at once.
        std::thread::sleep(Duration::from_millis(250));
        if let Ok(Some(_)) = recorder.0.try_wait() {
            let mut said = String::new();
            let _ = errors.by_ref().take(400).read_to_string(&mut said);
            why = format!("The microphone cannot be opened: {}", said.lines().next().unwrap_or(name));
            continue;
        }
        std::thread::spawn(move || {
            let mut errors = errors;
            let _ = std::io::copy(&mut errors, &mut std::io::sink());
        });
        std::thread::spawn(move || {
            let (mut buffer, mut half) = ([0u8; 6400], Vec::new());
            while !stop.load(Ordering::Relaxed) {
                match sound.read(&mut buffer) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => half.extend_from_slice(&buffer[..n]),
                }
                let whole = half.len() / 2 * 2;
                let part = half.drain(..whole).collect::<Vec<u8>>().chunks_exact(2).map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.0).collect();
                if to.send(part).is_err() {
                    return;
                }
            }
        });
        return Ok(Open(Box::new(recorder)));
    }
    Err(why)
}

#[cfg(not(target_os = "linux"))]
fn system(to: Sender<Vec<f32>>, stop: Arc<AtomicBool>) -> Result<Open, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host().default_input_device().ok_or("There is no microphone.")?;
    let config = device.default_input_config().map_err(|e| format!("The microphone cannot be used: {e}"))?;
    let (channels, rate, kind) = (config.channels() as usize, config.sample_rate() as usize, config.sample_format());
    let mut resampler = super::Resampler::new(rate);
    let mut feed = move |sound: Vec<f32>| {
        if !stop.load(Ordering::Relaxed) {
            let one: Vec<f32> = sound.chunks_exact(channels.max(1)).map(|f| f.iter().sum::<f32>() / channels.max(1) as f32).collect();
            let _ = to.send(resampler.run(&one));
        }
    };
    let lost = |_| {};
    let stream = match kind {
        cpal::SampleFormat::F32 => device.build_input_stream(config.into(), move |d: &[f32], _: &_| feed(d.to_vec()), lost, None),
        cpal::SampleFormat::I16 => device.build_input_stream(config.into(), move |d: &[i16], _: &_| feed(d.iter().map(|x| f32::from(*x) / 32768.0).collect()), lost, None),
        cpal::SampleFormat::U16 => device.build_input_stream(config.into(), move |d: &[u16], _: &_| feed(d.iter().map(|x| (f32::from(*x) - 32768.0) / 32768.0).collect()), lost, None),
        other => return Err(format!("The microphone gives its sound as {other}, which is not read here.")),
    }
    .map_err(|e| format!("The microphone cannot be opened: {e}"))?;
    stream.play().map_err(|e| format!("The microphone does not start: {e}"))?;
    Ok(Open(Box::new(stream)))
}
