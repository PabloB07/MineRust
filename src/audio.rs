//! Audio original procedural (mejora 5, 17-dic-2026).
//!
//! No se incluye ningún recurso de Mojang/Microsoft: TODOS los sonidos y
//! melodías se sintetizan en memoria en formato WAV PCM 16 bits mono a
//! 44 100 Hz (`synth_ambient`, `synth_jukebox`, `synth_cue`). La
//! reproducción usa un reproductor externo del sistema si está disponible
//! (`paplay`, `aplay` o `ffplay` en Linux; `afplay` en macOS; PowerShell
//! `SoundPlayer` en Windows) lanzado de forma asíncrona; si no hay ninguno
//! o el entorno es de pruebas/headless (`MC_AUTOTEST`, `MC_SMOKE`, `MC_AI`,
//! o `MC_AUDIO=0`/`MINERUST_AUDIO=0`) el audio queda desactivado sin
//! afectar al juego. `MC_AUDIO=1` fuerza la activación.
//!
//! - **Música ambiental**: melodía/pad original en bucle con pausas.
//! - **Jukebox**: cada disco (11) produce una melodía original distinta,
//!   sembrada por su ID; suena mientras el jukebox esté reproduciendo y se
//!   detiene al expulsar/terminar el disco (estado del jukebox intacto).
//! - **Efectos**: romper bloque, colocar bloque, daño al jugador, recoger
//!   objeto y clic de menú.
//! - La tecla `M` silencia/reactiva el audio.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use crate::jukebox::JukeboxRegistry;
use crate::menu::Screen;
use crate::player::Player;

/// Frecuencia de muestreo de todo el audio sintetizado.
pub const SAMPLE_RATE: u32 = 44_100;

/// Efectos de sonido breves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AudioCue {
    Break,
    Place,
    Hurt,
    Pickup,
    MenuClick,
}

impl AudioCue {
    pub fn name(self) -> &'static str {
        match self {
            AudioCue::Break => "break",
            AudioCue::Place => "place",
            AudioCue::Hurt => "hurt",
            AudioCue::Pickup => "pickup",
            AudioCue::MenuClick => "menu",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    fn min_interval_ms(self) -> u128 {
        match self {
            AudioCue::Break => 70,
            AudioCue::Place => 70,
            AudioCue::Hurt => 220,
            AudioCue::Pickup => 60,
            AudioCue::MenuClick => 100,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wave {
    Sine,
    Triangle,
    Square,
}

#[inline]
fn wave_sample(wave: Wave, phase: f32) -> f32 {
    match wave {
        Wave::Sine => (phase * std::f32::consts::TAU).sin(),
        Wave::Triangle => {
            let p = phase - phase.floor();
            if p < 0.5 {
                4.0 * p - 1.0
            } else {
                3.0 - 4.0 * p
            }
        }
        Wave::Square => {
            if phase - phase.floor() < 0.5 {
                0.55
            } else {
                -0.55
            }
        }
    }
}

/// Añade una nota con envolvente lineal ataque/liberación a `buf`.
fn add_note(buf: &mut Vec<f32>, start_s: f32, dur_s: f32, freq: f32, amp: f32, wave: Wave) {
    let s0 = (start_s * SAMPLE_RATE as f32).round().max(0.0) as usize;
    let n = (dur_s * SAMPLE_RATE as f32).round().max(1.0) as usize;
    if s0 + n > buf.len() {
        buf.resize(s0 + n, 0.0);
    }
    let attack = (0.012 * SAMPLE_RATE as f32).min(n as f32 * 0.25).max(1.0);
    let release = (0.06 * SAMPLE_RATE as f32).min(n as f32 * 0.45).max(1.0);
    if freq <= 0.0 {
        return;
    }
    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let fi = i as f32;
        let env = if fi < attack {
            fi / attack
        } else if fi > n as f32 - release {
            ((n as f32 - fi) / release).max(0.0)
        } else {
            1.0
        };
        // Ligero vibrato para que no suene excesivamente estéril.
        let vib = 1.0 + 0.0025 * (t * 5.0 * std::f32::consts::TAU).sin();
        let ph = t * freq * vib;
        buf[s0 + i] += wave_sample(wave, ph) * amp * env;
    }
}

/// Codifica muestras f32 [-1,1] como WAV PCM 16 bits mono 44.1 kHz.
pub fn encode_wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Añade una nota de pad suave: seno cálido con armónicos muy tenues,
/// ataque/liberación cosenoidales lentos y SIN vibrato (afinación estable,
/// sin batidos ásperos).
fn add_pad_note(buf: &mut Vec<f32>, start_s: f32, dur_s: f32, freq: f32, amp: f32) {
    let s0 = (start_s * SAMPLE_RATE as f32).round().max(0.0) as usize;
    let n = (dur_s * SAMPLE_RATE as f32).round().max(1.0) as usize;
    if s0 + n > buf.len() {
        buf.resize(s0 + n, 0.0);
    }
    let attack = (0.95 * SAMPLE_RATE as f32).min(n as f32 * 0.30).max(1.0);
    let release = (1.10 * SAMPLE_RATE as f32).min(n as f32 * 0.35).max(1.0);
    let nf = n as f32;
    for i in 0..n {
        let fi = i as f32;
        let env = if fi < attack {
            0.5 - 0.5 * (std::f32::consts::PI * (fi / attack)).cos()
        } else if fi > nf - release {
            0.5 - 0.5 * (std::f32::consts::PI * ((nf - fi) / release)).cos()
        } else {
            1.0
        };
        let t = fi / SAMPLE_RATE as f32;
        let ph = std::f32::consts::TAU * freq * t;
        let w = ph.sin() + 0.10 * (2.0 * ph).sin() + 0.03 * (3.0 * ph).sin();
        buf[s0 + i] += w * amp * env;
    }
}

/// Añade una campanilla/nota de piano suave con decaimiento exponencial
/// (ataque muy corto, sin transitorios metálicos ni vibrato).
fn add_chime(buf: &mut Vec<f32>, start_s: f32, dur_s: f32, freq: f32, amp: f32) {
    let s0 = (start_s * SAMPLE_RATE as f32).round().max(0.0) as usize;
    let n = (dur_s * SAMPLE_RATE as f32).round().max(1.0) as usize;
    if s0 + n > buf.len() {
        buf.resize(s0 + n, 0.0);
    }
    let nf = n as f32;
    let attack = (0.018 * SAMPLE_RATE as f32).max(1.0);
    let release = (0.12 * SAMPLE_RATE as f32).min(nf * 0.4).max(1.0);
    for i in 0..n {
        let fi = i as f32;
        let t = fi / SAMPLE_RATE as f32;
        let att = if fi < attack { fi / attack } else { 1.0 };
        let tail = if fi > nf - release {
            ((nf - fi) / release).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let env = att * tail * (-3.1 * t).exp();
        let ph = std::f32::consts::TAU * freq * t;
        let w = ph.sin() + 0.14 * (2.0 * ph).sin() + 0.04 * (3.0 * ph).sin();
        buf[s0 + i] += w * amp * env;
    }
}

/// Música ambiental original (16 s) para el Overworld/menús de juego:
/// un pad muy suave y cálido en Do mayor (I–vi–IV–V, sin notas fuera de
/// la escala ni vibrato) con campanillas pentatónicas espaciadas. Pensada
/// para sonar ligera y descansada de fondo, lejos de un MIDI áspero.
pub fn synth_ambient() -> Vec<u8> {
    let mut buf = vec![0.0f32; (16.2 * SAMPLE_RATE as f32) as usize];
    // Progresión diatónica en Do mayor: C – Am – F – G (sin alteraciones).
    let chords: [[f32; 4]; 4] = [
        [130.81, 196.00, 261.63, 329.63], // C3  G3  C4  E4
        [110.00, 164.81, 220.00, 261.63], // A2  E3  A3  C4
        [174.61, 220.00, 261.63, 329.63], // F3  A3  C4  E4
        [196.00, 246.94, 293.66, 392.00], // G3  B3  D4  G4
    ];
    let roots = [65.41, 55.00, 87.31, 98.00]; // C2 A1 F2 G2 (sub muy suave)
    for (i, ch) in chords.iter().enumerate() {
        let t = i as f32 * 4.0;
        for &f in ch.iter() {
            add_pad_note(&mut buf, t, 4.25, f, 0.034);
        }
        add_pad_note(&mut buf, t + 0.05, 4.05, roots[i], 0.030);
    }
    // Campanillas pentatónicas (Do–Re–Mi–Sol–La) suaves y espaciadas.
    let melody: [(f32, f32, f32); 12] = [
        (0.90, 659.25, 0.050),  // E5
        (2.20, 783.99, 0.038),  // G5
        (3.45, 523.25, 0.045),  // C5
        (4.75, 587.33, 0.044),  // D5
        (5.85, 659.25, 0.050),  // E5
        (7.05, 783.99, 0.038),  // G5
        (8.65, 659.25, 0.046),  // E5
        (9.80, 587.33, 0.040),  // D5
        (11.10, 523.25, 0.045), // C5
        (12.75, 587.33, 0.040), // D5
        (13.90, 659.25, 0.045), // E5
        (15.00, 523.25, 0.042), // C5
    ];
    for &(t, f, a) in &melody {
        add_chime(&mut buf, t, 1.25, f, a);
    }
    // Fundido final muy corto para que el bucle no chasquee.
    let fade = (0.15 * SAMPLE_RATE as f32) as usize;
    let len = buf.len();
    for i in 0..fade.min(len) {
        let g = i as f32 / fade as f32;
        buf[len - 1 - i] *= g;
    }
    encode_wav(&buf)
}

/// Melodía original e idéntica para cada disco (sembrada por su ítem).
pub fn synth_jukebox_disc(disc: u16) -> Vec<u8> {
    // Generador determinista (mismo disco -> misma melodía).
    let mut s = (disc as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(0xD1B5_4A32_D192_ED03);
    let mut next = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as u32
    };
    let scales: [[f32; 8]; 4] = [
        [220.0, 261.63, 293.66, 329.63, 392.0, 440.0, 523.25, 587.33],
        [196.0, 233.08, 261.63, 293.66, 349.23, 392.0, 466.16, 523.25],
        [246.94, 293.66, 329.63, 369.99, 440.0, 493.88, 587.33, 659.25],
        [174.61, 207.65, 233.08, 261.63, 311.13, 349.23, 415.30, 466.16],
    ];
    let scale = &scales[(disc as usize) % scales.len()];
    let base_step = 0.22f32 + ((disc as usize % 5) as f32) * 0.025;
    let steps = 64usize;
    let mut buf = vec![0.0f32; ((steps as f32 * base_step + 1.5) * SAMPLE_RATE as f32) as usize];
    let mut prev = 0usize;
    for step in 0..steps {
        let t = step as f32 * base_step;
        // Melodía: paseo determinista por la escala.
        let jump = (next() % 5) as usize;
        let idx = if step == 0 {
            (next() % 8) as usize
        } else {
            (prev + jump + 1) % scale.len()
        };
        prev = idx;
        let vel = 0.075 + ((next() % 5) as f32) * 0.012;
        add_note(&mut buf, t, base_step * 1.8, scale[idx], vel, Wave::Triangle);
        // Bajo cada 4 pasos.
        if step % 4 == 0 {
            let root = scale[(step / 4) % 3] * 0.25;
            add_note(&mut buf, t, base_step * 3.8, root, 0.11, Wave::Sine);
        }
        // Percusión suave en contratiempo.
        if step % 8 == 4 {
            add_note(&mut buf, t, 0.06, 120.0, 0.06, Wave::Sine);
        }
    }
    encode_wav(&buf)
}

/// Efectos de sonido originales (breves, sin assets externos).
pub fn synth_cue(cue: AudioCue) -> Vec<u8> {
    let dur = match cue {
        AudioCue::Break => 0.16,
        AudioCue::Place => 0.10,
        AudioCue::Hurt => 0.28,
        AudioCue::Pickup => 0.18,
        AudioCue::MenuClick => 0.06,
    };
    let mut buf = vec![0.0f32; (dur * SAMPLE_RATE as f32) as usize];
    match cue {
        AudioCue::Break => {
            // Ruido breve + golpe grave (romper bloque).
            let mut h = 0x1234_5678u32;
            for (i, v) in buf.iter_mut().enumerate() {
                h = h.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = ((h >> 16) as f32 / 32768.0 - 1.0) * 0.22;
                let t = i as f32 / SAMPLE_RATE as f32;
                let env = (1.0 - t / dur).max(0.0);
                *v = noise * env * env + (t * 90.0 * std::f32::consts::TAU).sin() * 0.20 * env;
            }
        }
        AudioCue::Place => {
            add_note(&mut buf, 0.0, dur, 150.0, 0.26, Wave::Triangle);
            add_note(&mut buf, 0.01, dur * 0.7, 90.0, 0.16, Wave::Sine);
        }
        AudioCue::Hurt => {
            let n = 0.14;
            for i in 0..(n * SAMPLE_RATE as f32) as usize {
                let t = i as f32 / SAMPLE_RATE as f32;
                let f = 240.0 - 900.0 * t;
                let env = (1.0 - t / n).max(0.0);
                let ph = t * f;
                let sample = wave_sample(Wave::Square, ph) * 0.24 * env;
                if let Some(v) = buf.get_mut(i) {
                    *v += sample;
                }
            }
        }
        AudioCue::Pickup => {
            add_note(&mut buf, 0.0, 0.08, 660.0, 0.20, Wave::Sine);
            add_note(&mut buf, 0.07, 0.10, 990.0, 0.18, Wave::Sine);
        }
        AudioCue::MenuClick => {
            add_note(&mut buf, 0.0, dur, 880.0, 0.18, Wave::Square);
        }
    }
    encode_wav(&buf)
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlayerKind {
    PaPlay,
    APlay,
    Ffplay,
    Afplay,
    PowerShell,
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{}.exe", name));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

fn detect_player() -> Option<PlayerKind> {
    #[cfg(target_os = "macos")]
    {
        if find_in_path("afplay").is_some() {
            return Some(PlayerKind::Afplay);
        }
        return None;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = find_in_path("powershell");
        return Some(PlayerKind::PowerShell);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if find_in_path("paplay").is_some() {
            return Some(PlayerKind::PaPlay);
        }
        if find_in_path("aplay").is_some() {
            return Some(PlayerKind::APlay);
        }
        if find_in_path("ffplay").is_some() {
            return Some(PlayerKind::Ffplay);
        }
        None
    }
}

fn audio_enabled_from_env() -> bool {
    if cfg!(test) {
        return false;
    }
    if let Ok(v) = std::env::var("MINERUST_AUDIO").or_else(|_| std::env::var("MC_AUDIO")) {
        if v == "0" {
            return false;
        }
        if v == "1" {
            return true;
        }
    }
    // Modos de prueba/automatización: silencio por defecto.
    if std::env::var("MC_AUTOTEST").is_ok()
        || std::env::var("MC_SMOKE").is_ok()
        || std::env::var("MC_AI").is_ok()
    {
        return false;
    }
    true
}

/// Gestor de audio del juego (original, procedural y opcional).
pub struct AudioManager {
    enabled: bool,
    muted: bool,
    player: Option<PlayerKind>,
    dir: PathBuf,
    files: HashMap<u32, PathBuf>,
    ambient: Option<Child>,
    ambient_gap: f32,
    jukebox: Option<Child>,
    current_disc: Option<u16>,
    sfx: Vec<Child>,
    last_cue: [Option<Instant>; 5],
    last_health: i32,
}

impl AudioManager {
    pub fn new() -> AudioManager {
        let enabled = audio_enabled_from_env();
        AudioManager {
            enabled,
            muted: false,
            player: if enabled { detect_player() } else { None },
            dir: std::env::temp_dir(),
            files: HashMap::new(),
            ambient: None,
            ambient_gap: 1.5,
            jukebox: None,
            current_disc: None,
            sfx: Vec::new(),
            last_cue: [None; 5],
            last_health: 20,
        }
    }

    /// Gestor silencioso (pruebas unitarias / modo headless).
    pub fn disabled() -> AudioManager {
        let mut a = AudioManager::new();
        a.enabled = false;
        a
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled && self.player.is_some()
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    /// Silencia o reactiva el audio (tecla M). Devuelve el nuevo estado.
    pub fn toggle_mute(&mut self) -> bool {
        self.muted = !self.muted;
        if self.muted {
            self.stop_ambient();
            self.stop_jukebox();
            for c in self.sfx.iter_mut() {
                let _ = c.kill();
            }
            self.sfx.clear();
        } else {
            self.ambient_gap = 0.5;
        }
        self.muted
    }

    fn spawn_path(&self, path: &Path) -> Option<Child> {
        let kind = self.player?;
        let mut cmd = match kind {
            PlayerKind::PaPlay => {
                let mut c = Command::new("paplay");
                c.arg(path);
                c
            }
            PlayerKind::APlay => {
                let mut c = Command::new("aplay");
                c.arg("-q").arg(path);
                c
            }
            PlayerKind::Ffplay => {
                let mut c = Command::new("ffplay");
                c.arg("-nodisp").arg("-autoexit").arg("-loglevel").arg("quiet").arg(path);
                c
            }
            PlayerKind::Afplay => {
                let mut c = Command::new("afplay");
                c.arg(path);
                c
            }
            PlayerKind::PowerShell => {
                let mut c = Command::new("powershell");
                let p = path.to_string_lossy().replace('\'', "''");
                c.arg("-NoProfile")
                    .arg("-NonInteractive")
                    .arg("-Command")
                    .arg(format!("(New-Object System.Media.SoundPlayer '{}').PlaySync()", p));
                c
            }
        };
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
    }

    /// Escribe (una vez por proceso y clave) un WAV en el directorio temporal.
    fn ensure_file(
        &mut self,
        key: u32,
        name: &str,
        synth: impl FnOnce() -> Vec<u8>,
    ) -> Option<PathBuf> {
        if let Some(p) = self.files.get(&key) {
            if p.is_file() {
                return Some(p.clone());
            }
        }
        let path = self
            .dir
            .join(format!("minerust_{}_{}.wav", std::process::id(), name));
        let wav = synth();
        let mut f = std::fs::File::create(&path).ok()?;
        f.write_all(&wav).ok()?;
        drop(f);
        self.files.insert(key, path.clone());
        Some(path)
    }

    /// Reproduce un efecto de sonido breve (con limitación de frecuencia).
    pub fn play_cue(&mut self, cue: AudioCue) {
        if !self.is_enabled() || self.muted {
            return;
        }
        let now = Instant::now();
        let idx = cue.index();
        if let Some(prev) = self.last_cue[idx] {
            if now.duration_since(prev).as_millis() < cue.min_interval_ms() {
                return;
            }
        }
        self.last_cue[idx] = Some(now);
        let key = 10 + idx as u32;
        let Some(path) = self.ensure_file(key, cue.name(), || synth_cue(cue)) else {
            return;
        };
        if let Some(child) = self.spawn_path(&path) {
            self.sfx.push(child);
            while self.sfx.len() > 8 {
                let mut old = self.sfx.remove(0);
                let _ = old.kill();
                let _ = old.wait();
            }
        }
    }

    fn stop_ambient(&mut self) {
        if let Some(mut c) = self.ambient.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn stop_jukebox(&mut self) {
        if let Some(mut c) = self.jukebox.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Un frame: detecta daño (sonido Hurt), sincroniza la música del
    /// jukebox y mantiene la música ambiental con pausas.
    pub fn tick(
        &mut self,
        dt: f32,
        player: &Player,
        jukeboxes: &JukeboxRegistry,
        screen: Screen,
    ) {
        // Recolectar hijos terminados.
        self.sfx.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        if let Some(c) = &mut self.ambient {
            if !matches!(c.try_wait(), Ok(None)) {
                self.ambient = None;
            }
        }
        if let Some(c) = &mut self.jukebox {
            if !matches!(c.try_wait(), Ok(None)) {
                self.jukebox = None;
            }
        }
        // Daño recibido -> efecto Hurt (solo en partida viva).
        if self.last_health <= 0 {
            self.last_health = player.health;
        }
        if player.health < self.last_health && screen == Screen::Playing {
            self.play_cue(AudioCue::Hurt);
        }
        self.last_health = player.health;
        if !self.is_enabled() || self.muted {
            return;
        }
        let playing_disc = jukeboxes
            .values()
            .find(|st| st.playing)
            .map(|st| st.disc);
        match playing_disc {
            Some(disc) => {
                self.ambient_gap = 8.0;
                if self.current_disc != Some(disc) {
                    self.stop_ambient();
                    self.stop_jukebox();
                    self.current_disc = Some(disc);
                    let name = format!("disc_{}", disc);
                    if let Some(path) = self.ensure_file(
                        1000 + disc as u32,
                        &name,
                        || synth_jukebox_disc(disc),
                    ) {
                        self.jukebox = self.spawn_path(&path);
                    }
                } else if self.jukebox.is_none() {
                    // El disco sigue sonando en el estado del jukebox:
                    // repetir la melodía original hasta que pare/expulse.
                    let name = format!("disc_{}", disc);
                    if let Some(path) = self.ensure_file(
                        1000 + disc as u32,
                        &name,
                        || synth_jukebox_disc(disc),
                    ) {
                        self.jukebox = self.spawn_path(&path);
                    }
                }
            }
            None => {
                if self.current_disc.is_some() {
                    self.stop_jukebox();
                    self.current_disc = None;
                    self.ambient_gap = 2.0;
                }
                if screen == Screen::Playing {
                    if self.ambient.is_none() {
                        if self.ambient_gap > 0.0 {
                            self.ambient_gap -= dt.max(0.0);
                        } else if let Some(path) = self.ensure_file(
                            1,
                            "ambient",
                            synth_ambient,
                        ) {
                            self.ambient = self.spawn_path(&path);
                            // Pausa tras el final de la pista (16 s).
                            self.ambient_gap = 6.0;
                        }
                    }
                } else {
                    self.stop_ambient();
                }
            }
        }
    }
}

impl Drop for AudioManager {
    fn drop(&mut self) {
        self.stop_ambient();
        self.stop_jukebox();
        for c in self.sfx.iter_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.sfx.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_info(bytes: &[u8]) -> (u32, u16, u16, u32, usize) {
        assert!(bytes.len() >= 44);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
        let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
        let bits = u16::from_le_bytes([bytes[34], bytes[35]]);
        let data_len = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
        assert_eq!(&bytes[36..40], b"data");
        (rate, channels, bits, data_len, bytes.len())
    }

    #[test]
    fn wav_valido_y_no_silencioso() {
        for (name, bytes) in [
            ("ambient", synth_ambient()),
            ("disc_13", synth_jukebox_disc(crate::items::DISC_13)),
            ("disc_cat", synth_jukebox_disc(crate::items::DISC_CAT)),
            ("break", synth_cue(AudioCue::Break)),
            ("place", synth_cue(AudioCue::Place)),
            ("hurt", synth_cue(AudioCue::Hurt)),
            ("pickup", synth_cue(AudioCue::Pickup)),
            ("menu", synth_cue(AudioCue::MenuClick)),
        ] {
            let (rate, ch, bits, data_len, len) = wav_info(&bytes);
            assert_eq!(rate, SAMPLE_RATE, "{}", name);
            assert_eq!(ch, 1);
            assert_eq!(bits, 16);
            assert_eq!(len, 44 + data_len as usize);
            let samples: Vec<i16> = bytes[44..]
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect();
            let energy: f64 = samples
                .iter()
                .map(|&s| (s as f64 / 32768.0).powi(2))
                .sum();
            let rms = (energy / samples.len().max(1) as f64).sqrt();
            assert!(rms > 0.005, "{} demasiado silencioso (rms={})", name, rms);
        }
    }

    /// La música ambiental debe ser ligera y limpia: sin clipping,
    /// sin saltos bruscos entre muestras y con volumen moderado.
    #[test]
    fn ambiente_suave_sin_clipping_ni_saltos() {
        let bytes = synth_ambient();
        let samples: Vec<f32> = bytes[44..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect();
        let peak = samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
        let max_jump = samples
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(peak > 0.05 && peak < 0.60, "peak={}", peak);
        assert!(rms > 0.015 && rms < 0.25, "rms={}", rms);
        assert!(max_jump < 0.08, "salto brusco entre muestras: {}", max_jump);
        assert!(
            samples.len() as u32 >= 15 * SAMPLE_RATE,
            "la pista debe durar al menos 15 s"
        );
    }

    #[test]
    fn melodias_originales_distintas_y_deterministas() {
        let a = synth_jukebox_disc(crate::items::DISC_13);
        let a2 = synth_jukebox_disc(crate::items::DISC_13);
        let b = synth_jukebox_disc(crate::items::DISC_CAT);
        assert_eq!(a, a2, "mismo disco => misma melodía");
        assert_ne!(a, b, "discos distintos => melodías distintas");
        let all: Vec<Vec<u8>> = crate::items::MUSIC_DISCS
            .iter()
            .map(|&d| synth_jukebox_disc(d))
            .collect();
        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j], "discos {} y {}", i, j);
            }
        }
        // Los cinco efectos son distintos entre sí.
        let cues = [
            AudioCue::Break,
            AudioCue::Place,
            AudioCue::Hurt,
            AudioCue::Pickup,
            AudioCue::MenuClick,
        ];
        for i in 0..cues.len() {
            for j in (i + 1)..cues.len() {
                assert_ne!(synth_cue(cues[i]), synth_cue(cues[j]));
            }
        }
    }

    #[test]
    fn manager_silencioso_y_mute() {
        let mut a = AudioManager::disabled();
        assert!(!a.is_enabled());
        assert!(!a.is_muted());
        // play_cue/tick no deben fallar ni lanzar procesos.
        a.play_cue(AudioCue::Break);
        let player = Player::new(macroquad::math::vec3(0.0, 10.0, 0.0));
        let reg = JukeboxRegistry::new();
        a.tick(0.016, &player, &reg, Screen::Playing);
        assert!(a.toggle_mute());
        assert!(!a.toggle_mute());
        assert_eq!(a.sfx.len(), 0);
        assert!(!a.is_enabled());
    }
}
