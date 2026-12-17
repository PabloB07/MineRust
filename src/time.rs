//! Ciclo día/noche (Fase 8; wiki [Daytime](https://minecraft.wiki/w/Daytime)
//! y [Light](https://minecraft.wiki/w/Light)).
//!
//! Un día completo dura 24000 ticks de juego (20 minutos reales a 20
//! ticks/s). Mapa de tiempos (wiki Daytime):
//!
//! - tick 0     = inicio del día (los mundos nuevos empiezan aquí).
//! - tick 1000  = `/time set day`.
//! - tick 6000  = mediodía (sol en el cénit).
//! - tick 12000 = inicio del ocaso.
//! - tick 13000 = inicio de la noche.
//! - tick 18000 = medianoche (luna en el cénit).
//! - tick 23000 = inicio del amanecer.
//!
//! La **luz de cielo interna** (wiki Light, tiempo despejado) baja de 15 a
//! 4 durante el ocaso y sube de vuelta al amanecer, con los tramos exactos
//! de la tabla de la wiki (cada nivel ocupa ~160 ticks). Se usa en el
//! motor de luz (Fase 8) y, en fases futuras, para el spawn de mobs
//! hostiles (wiki: spawn con luz interna <= 7 y luz de bloque 0).
//!
//! El Sol y la Luna salen por el ESTE (corregido en Beta 1.9 Pre-release 4,
//! incluido en Java 1.0). En este mundo el este es +X:
//! `sun_dir(0) = (+1, 0, 0)` (horizonte este), `sun_dir(6000)` cénit,
//! `moon_dir` es la dirección opuesta.
//!
//! Dormir (wiki Bed / Daytime): la cama solo puede usarse entre los ticks
//! 12542 y 23459 ("beds can be used" / "can no longer be used"); al
//! dormir, el ciclo avanza al alba (tick 0) y el punto de reaparición pasa
//! a ser la cama. El ciclo se pausa cuando el juego está en pausa.

/// Ticks de un día completo (wiki Daytime: 24000 = 20 min).
pub const DAY_TICKS: u32 = 24000;
/// Ticks de juego por segundo real (Minecraft: 20 ticks/s).
pub const TICKS_PER_SEC: f32 = 20.0;

/// Tramos exactos de la luz de cielo interna por tick (wiki Light, tabla
/// "internal sky light" con tiempo despejado y sky light geométrica 15).
/// Cada rango es inclusivo en ambos extremos. Fuera de estos tramos la luz
/// es 15 (de 23961 a 12040, cruzando la medianoche).
const INTERNAL_SKY_RANGES: &[(u32, u32, u8)] = &[
    // Ocaso: bajando de 15.
    (12041, 12209, 14),
    (12210, 12376, 13),
    (12377, 12541, 12),
    (12542, 12704, 11),
    (12705, 12866, 10),
    (12867, 13026, 9),
    (13027, 13187, 8),
    (13188, 13347, 7),
    (13348, 13508, 6),
    (13509, 13669, 5),
    (13670, 22330, 4),
    // Amanecer: subiendo de vuelta a 15.
    (22331, 22491, 5),
    (22492, 22652, 6),
    (22653, 22812, 7),
    (22813, 22973, 8),
    (22974, 23134, 9),
    (23135, 23296, 10),
    (23297, 23459, 11),
    (23460, 23623, 12),
    (23624, 23790, 13),
    (23791, 23960, 14),
];

/// Luz de cielo interna en un tick dado (0..=15; wiki Light).
/// `tick` se reduce módulo [`DAY_TICKS`].
pub fn internal_sky_light(tick: u32) -> u8 {
    let t = tick % DAY_TICKS;
    // 15 desde 23961 hasta 12040 (cruzando el 0).
    if t >= 23961 || t <= 12040 {
        return 15;
    }
    for &(lo, hi, lvl) in INTERNAL_SKY_RANGES {
        if t >= lo && t <= hi {
            return lvl;
        }
    }
    15
}

/// ¿Se puede dormir en una cama en este tick? (wiki Bed/Daytime: entre
/// los ticks 12542 y 23459, ambos inclusivos; tiempo despejado).
#[inline]
pub fn can_sleep(tick: u32) -> bool {
    let t = tick % DAY_TICKS;
    (12542..=23459).contains(&t)
}
/// Estado del reloj del mundo: tick entero (0..24000) + acumulador de
/// sub-tick para advances con dt fraccional. Solo avanza cuando el juego
/// está "activo" (en partida; en pausa el ciclo se detiene, wiki Daytime).
#[derive(Clone, Debug)]
pub struct TimeState {
    /// Tick actual del ciclo día/noche (0..DAY_TICKS).
    pub tick: u32,
    /// Acumulador de fracción de tick (no serializado; se reinicia al cargar).
    acc: f32,
}

impl TimeState {
    /// Reloj nuevo: los mundos nuevos empiezan en el tick 0 (wiki Daytime).
    pub fn new() -> Self {
        TimeState { tick: 0, acc: 0.0 }
    }

    /// Fija el tick (se reduce módulo [`DAY_TICKS`] y limpia el acumulador).
    pub fn set_tick(&mut self, tick: u32) {
        self.tick = tick % DAY_TICKS;
        self.acc = 0.0;
    }

    /// Avanza el reloj `dt` segundos de juego si `active`. Cada tick son
    /// 1/20 s (wiki: 20 ticks/s); los sub-ticks se acumulan en `acc`.
    pub fn advance(&mut self, dt: f32, active: bool) {
        if !active || dt <= 0.0 {
            return;
        }
        self.acc += dt * TICKS_PER_SEC;
        while self.acc >= 1.0 {
            self.acc -= 1.0;
            self.tick = (self.tick + 1) % DAY_TICKS;
        }
    }

    /// Luz de cielo interna correspondiente al tick actual.
    #[inline]
    pub fn internal_sky(&self) -> u8 {
        internal_sky_light(self.tick)
    }

    /// ¿Se puede dormir ahora? (wiki Bed).
    #[inline]
    pub fn can_sleep(&self) -> bool {
        can_sleep(self.tick)
    }
}
/// Dirección del Sol en un tick (vector unitario; este = +X). Rotación
/// uniforme: tick 0 = horizonte este (amanecer), 6000 = cénit,
/// 12000 = horizonte oeste (ocaso), 18000 = nadir.
pub fn sun_dir(tick: u32) -> (f32, f32, f32) {
    let th = std::f32::consts::TAU * (tick % DAY_TICKS) as f32 / DAY_TICKS as f32;
    (th.cos(), th.sin(), 0.0)
}

/// Dirección de la Luna: exactamente opuesta al Sol.
pub fn moon_dir(tick: u32) -> (f32, f32, f32) {
    let (x, y, z) = sun_dir(tick);
    (-x, -y, -z)
}

/// Color del cielo de día (el mismo `SKY` original del clon).
pub const SKY_DAY: (f32, f32, f32) = (0.55, 0.78, 0.95);
/// Color del cielo nocturno (azul muy oscuro).
pub const SKY_NIGHT: (f32, f32, f32) = (0.012, 0.016, 0.05);

/// Factor día 0..1 para el VISUAL del cielo: 1.0 de día ([0,12000)),
/// rampa suave en el ocaso ([12000,13000)), 0.0 de noche
/// ([13000,23000)), rampa en el amanecer ([23000,24000)). Los tramos
/// siguen la wiki Daytime; la interpolación suave es propia del clon.
pub fn day_factor(tick: u32) -> f32 {
    let t = tick % DAY_TICKS;
    let raw = if t < 12000 {
        1.0
    } else if t < 13000 {
        1.0 - (t - 12000) as f32 / 1000.0
    } else if t < 23000 {
        0.0
    } else {
        (t - 23000) as f32 / 1000.0
    };
    // smoothstep para que la transición no sea demasiado abrupta.
    raw * raw * (3.0 - 2.0 * raw)
}

/// Color del fondo (cielo) para un tick: interpolación día↔noche más una
/// tinte anaranjado en el pico del ocaso/amanecer (horizonte).
pub fn sky_color(tick: u32) -> (f32, f32, f32) {
    let t = tick % DAY_TICKS;
    let f = day_factor(t);
    let lerp = |a: f32, b: f32| a + (b - a) * f;
    let mut c = (lerp(SKY_NIGHT.0, SKY_DAY.0), lerp(SKY_NIGHT.1, SKY_DAY.1), lerp(SKY_NIGHT.2, SKY_DAY.2));
    // Tinte naranja: pico a mitad del ocaso (12500) y del amanecer (23500).
    let tint = if (12000..13000).contains(&t) {
        1.0 - (t as f32 - 12500.0).abs() / 500.0
    } else if (23000..DAY_TICKS).contains(&t) {
        1.0 - (t as f32 - 23500.0).abs() / 500.0
    } else {
        0.0
    };
    if tint > 0.0 {
        let k = 0.40 * tint;
        c = (
            c.0 + (1.00 - c.0) * k,
            c.1 + (0.52 - c.1) * k,
            c.2 + (0.22 - c.2) * k,
        );
    }
    c
}

/// Direcciones deterministas de estrellas (hemisferio superior, vector
/// unitario) para el cielo nocturno. Se calculan una sola vez.
pub fn star_dirs() -> &'static [(f32, f32, f32)] {
    use std::sync::OnceLock;
    static STARS: OnceLock<Vec<(f32, f32, f32)>> = OnceLock::new();
    STARS.get_or_init(|| {
        let n = 140usize;
        let mut v = Vec::with_capacity(n);
        for i in 0..n as u64 {
            // splitmix64 determinista por estrella.
            let mut s = i.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA24D_1C28_5F51_9E77;
            let mut next = move || {
                s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = s;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^= z >> 31;
                (z >> 11) as f32 / ((1u64 << 53) as f32)
            };
            let _ = next();
            let y = next() * 0.95 + 0.05; // altura: hemisferio superior
            let th = next() * std::f32::consts::TAU;
            let r = (1.0 - y * y).max(0.0).sqrt();
            v.push((r * th.cos(), y, r * th.sin()));
        }
        v
    })
}

/// Reloj con formato "HH:MM" donde tick 0 = 06:00 (wiki Daytime:
/// medianoche = 18000, mediodía = 6000; 1000 ticks = 1 hora).
pub fn clock_string(tick: u32) -> String {
    let t = (tick % DAY_TICKS) as u32;
    let hours = (t / 1000 + 6) % 24;
    let minutes = (t % 1000) * 60 / 1000;
    format!("{:02}:{:02}", hours, minutes)
}
// __CHUNK6__

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_world_starts_at_tick_zero() {
        let t = TimeState::new();
        assert_eq!(t.tick, 0);
        // wiki Daytime: tick 0 = inicio del día, luz de cielo 15.
        assert_eq!(t.internal_sky(), 15);
        assert!((day_factor(0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn internal_sky_wiki_table() {
        // Tramos exactos de la tabla de la wiki Light.
        assert_eq!(internal_sky_light(0), 15);
        assert_eq!(internal_sky_light(6000), 15);
        assert_eq!(internal_sky_light(12040), 15);
        assert_eq!(internal_sky_light(12041), 14);
        assert_eq!(internal_sky_light(12209), 14);
        assert_eq!(internal_sky_light(12210), 13);
        assert_eq!(internal_sky_light(12376), 13);
        assert_eq!(internal_sky_light(12377), 12);
        assert_eq!(internal_sky_light(12541), 12);
        assert_eq!(internal_sky_light(12542), 11);
        assert_eq!(internal_sky_light(13669), 5);
        assert_eq!(internal_sky_light(13670), 4);
        assert_eq!(internal_sky_light(18000), 4);
        assert_eq!(internal_sky_light(22330), 4);
        assert_eq!(internal_sky_light(22331), 5);
        assert_eq!(internal_sky_light(23459), 11);
        assert_eq!(internal_sky_light(23460), 12);
        assert_eq!(internal_sky_light(23960), 14);
        assert_eq!(internal_sky_light(23961), 15);
        assert_eq!(internal_sky_light(23999), 15);
    }

    #[test]
    fn internal_sky_wraps_and_clamps() {
        assert_eq!(internal_sky_light(24000), 15);
        assert_eq!(internal_sky_light(36000), internal_sky_light(12000));
        // La luz interna nunca supera 15 ni baja de 0.
        for t in 0..DAY_TICKS {
            let l = internal_sky_light(t);
            assert!((4..=15).contains(&l), "tick {t} luz {l}");
        }
    }

    #[test]
    fn sleep_window_matches_wiki() {
        // wiki Bed: "beds can be used" desde 12542 hasta 23459.
        assert!(!can_sleep(12541));
        assert!(can_sleep(12542));
        assert!(can_sleep(18000));
        assert!(can_sleep(23459));
        assert!(!can_sleep(23460));
        assert!(!can_sleep(0));
        assert!(!can_sleep(12000));
    }

    #[test]
    fn advance_ticks_at_20_per_second() {
        let mut t = TimeState::new();
        t.advance(1.0, true);
        assert_eq!(t.tick, 20);
        t.advance(0.05, true); // 1 tick
        assert_eq!(t.tick, 21);
        // Sub-tick acumulado: 0.04 s = 0.8 ticks, aún no avanza.
        let mut t2 = TimeState::new();
        t2.advance(0.04, true);
        assert_eq!(t2.tick, 0);
        t2.advance(0.02, true); // acumula hasta 1.0 tick
        assert_eq!(t2.tick, 1);
    }

    #[test]
    fn advance_stops_when_paused() {
        let mut t = TimeState::new();
        t.advance(5.0, false); // en pausa: el ciclo se detiene
        assert_eq!(t.tick, 0);
        t.advance(5.0, true);
        assert_eq!(t.tick, 100);
    }

    #[test]
    fn advance_wraps_at_day_ticks() {
        let mut t = TimeState::new();
        t.set_tick(DAY_TICKS - 5);
        t.advance(0.5, true); // 10 ticks -> cruza el 0
        assert_eq!(t.tick, 5);
    }

    #[test]
    fn set_tick_normalizes() {
        let mut t = TimeState::new();
        t.set_tick(25000);
        assert_eq!(t.tick, 1000);
        t.set_tick(48000);
        assert_eq!(t.tick, 0);
    }

    #[test]
    fn sun_rises_in_the_east() {
        // Beta 1.9 Pre4 (Java 1.0): el Sol sale por el Este (+X).
        let (x, y, _) = sun_dir(0);
        assert!((x - 1.0).abs() < 1e-5 && y.abs() < 1e-5, "tick 0: {x},{y}");
        let (x, y, _) = sun_dir(6000);
        assert!(x.abs() < 1e-5 && (y - 1.0).abs() < 1e-5, "tick 6000: {x},{y}");
        let (x, y, _) = sun_dir(12000);
        assert!((x + 1.0).abs() < 1e-5 && y.abs() < 1e-5, "tick 12000: {x},{y}");
        let (_, y, _) = sun_dir(18000);
        assert!((y + 1.0).abs() < 1e-5, "tick 18000: {y}");
        // La luna es siempre la dirección opuesta.
        let s = sun_dir(9500);
        let m = moon_dir(9500);
        assert!((s.0 + m.0).abs() < 1e-5 && (s.1 + m.1).abs() < 1e-5 && (s.2 + m.2).abs() < 1e-5);
    }

    #[test]
    fn day_factor_transitions() {
        assert!((day_factor(0) - 1.0).abs() < 1e-6);
        assert!((day_factor(11999) - 1.0).abs() < 1e-3);
        assert!(day_factor(12500) > 0.4 && day_factor(12500) < 0.6);
        assert!(day_factor(13000).abs() < 1e-6);
        assert!(day_factor(18000).abs() < 1e-6);
        assert!(day_factor(23000).abs() < 1e-6);
        assert!((day_factor(23500) - 0.5).abs() < 1e-6);
        assert!((day_factor(23999) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn sky_color_day_and_night() {
        let day = sky_color(6000);
        assert!((day.0 - SKY_DAY.0).abs() < 1e-5);
        let night = sky_color(18000);
        assert!((night.0 - SKY_NIGHT.0).abs() < 1e-5);
        // En el ocaso hay tinte naranja: el rojo sube sobre el azul de noche.
        let dusk = sky_color(12500);
        assert!(dusk.0 > SKY_NIGHT.0 + 0.15, "ocaso {:?}", dusk);
    }

    #[test]
    fn stars_are_deterministic_and_upper_hemisphere() {
        let a = star_dirs();
        assert_eq!(a.len(), 140);
        assert_eq!(a[0], star_dirs()[0]);
        for &(x, y, z) in a {
            assert!(y > 0.0, "estrella bajo el horizonte: {x},{y},{z}");
            let r = (x * x + y * y + z * z).sqrt();
            assert!((r - 1.0).abs() < 1e-3, "radio {r}");
        }
    }

    #[test]
    fn clock_string_matches_wiki_anchors() {
        // tick 0 = 06:00 (inicio del día), 18000 = medianoche.
        assert_eq!(clock_string(0), "06:00");
        assert_eq!(clock_string(6000), "12:00");
        assert_eq!(clock_string(18000), "00:00");
        assert_eq!(clock_string(23000), "05:00");
        assert_eq!(clock_string(24500), "06:30"); // se reduce módulo 24000
    }
}
