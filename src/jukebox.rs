//! Jukebox + discos de música (Fase 17B).
//!
//! Wiki: [Jukebox] y [Music_Disc] (`.wiki_research/*_2011.wiki`,
//! revisiones de noviembre de 2011 — Jukebox_2011 rev 205714,
//! Music_Disc_2011 rev 194731).
//!
//! - Wiki Jukebox: «Right clicking … while a Music Disc is equipped
//!   will make it play … Right clicking on the jukebox again will
//!   stop the music and eject the disc. Music discs only play once».
//!   El clon implementa ese ciclo exacto (§5 del diseño congelado):
//!   insertar+reproducir una vez, parar+eyectar con otro clic.
//! - Wiki Music_Disc: «The Music Discs "13" and "cat" … are also
//!   dropped when a [[Creeper]] is killed by a [[Skeleton]]'s
//!   [[arrow]]» (mobs.rs `drop_loot`, rama Creeper). Los otros 9
//!   discos sólo son obtenibles con `give`/creativo («the other nine
//!   music discs can not yet be obtained without Creative mode»).
//! - **Audio**: el estado (`playing`/`elapsed`) se persiste igual que
//!   antes; desde la mejora 5 `audio.rs` sintetiza una melodía original
//!   por disco y la reproduce mientras `playing` sea true (con
//!   reproductor externo del sistema; silencioso si no hay audio). El
//!   radio de audibilidad de 75 bloques de la wiki se simplifica a la
//!   reproducción global del cliente.

use crate::items;

/// Estado de UNA jukebox (wiki Jukebox_2011: un disco, reproduce una
/// vez). Vive en `Boot.jukeboxes` indexado por la posición del bloque.
#[derive(Clone, Debug)]
pub struct JukeboxState {
    /// Disco insertado (uno de `items::MUSIC_DISCS`).
    pub disc: u16,
    /// ¿Reproduciendo ahora? (`false` = disco dentro, en silencio).
    pub playing: bool,
    /// Segundos reproducidos de la pista actual (0..duración).
    pub elapsed: f32,
}

impl JukeboxState {
    /// Estado inicial al insertar un disco: reproduce desde el
    /// segundo 0.
    pub fn insert(disc: u16) -> JukeboxState {
        JukeboxState {
            disc,
            playing: true,
            elapsed: 0.0,
        }
    }
}

/// Registro de jukeboxes con disco indexado por la posición del
/// bloque (mismo patrón que `ChestRegistry`/brewing). BTreeMap para
/// orden determinista (guardado + volcados de la IA).
pub type JukeboxRegistry = std::collections::BTreeMap<(i32, i32, i32), JukeboxState>;

/// Duración de una pista en segundos. Wiki Music_Disc_2011 (Trivia):
/// «CAT lasts roughly four minutes and 13 last about two» → `cat`
/// 240 s y `13` 120 s; los otros 9 NO tienen duración en la wiki →
/// relleno documentado 180 s (ROADMAP 17B §3/§10).
#[inline]
pub fn disc_duration(disc: u16) -> f32 {
    match disc {
        items::DISC_13 => 120.0,
        items::DISC_CAT => 240.0,
        _ => 180.0,
    }
}

/// Un tick de juego (20 Hz) sobre el estado de una jukebox. Wiki:
/// «Music discs only play once» → al terminar la duración,
/// `playing = false` y el disco QUEDA dentro (hay que eyectarlo y
/// re-insertarlo para volver a reproducir). Devuelve true si la
/// pista TERMINÓ este tick. El registro completo lo tickúa
/// `tick_jukeboxes` (main.rs) entrada a entrada — con el chequeo de
/// existencia del bloque (patrón brewing/hornos).
pub fn tick_state(st: &mut JukeboxState) -> bool {
    if !st.playing {
        return false;
    }
    st.elapsed += 1.0 / 20.0;
    if st.elapsed >= disc_duration(st.disc) {
        st.playing = false;
        st.elapsed = 0.0;
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fase 17B: duraciones de pista (wiki + relleno documentado).
    #[test]
    fn fase17b_disc_durations() {
        assert_eq!(disc_duration(items::DISC_13), 120.0);
        assert_eq!(disc_duration(items::DISC_CAT), 240.0);
        assert_eq!(disc_duration(items::DISC_BLOCKS), 180.0);
        assert_eq!(disc_duration(items::DISC_11), 180.0);
    }

    /// Fase 17B: «Music discs only play once» — al superar la
    /// duración la reproducción termina (one-shot) y el disco queda.
    #[test]
    fn fase17b_play_once() {
        let mut st = JukeboxState::insert(items::DISC_13);
        assert!(st.playing);
        // 120 s = 2400 ticks. A 20 Hz, 2399 ticks NO terminan.
        for _ in 0..2399 {
            assert!(!tick_state(&mut st));
        }
        assert!(st.playing);
        // El tick 2400 SÍ termina.
        assert!(tick_state(&mut st));
        assert!(!st.playing);
        assert_eq!(st.elapsed, 0.0);
        // Ticks posteriores: ya no hay nada que avanzar.
        assert!(!tick_state(&mut st));
        assert_eq!(st.elapsed, 0.0);
    }

    /// Fase 17B: sólo avanzan las jukeboxes REPRODUCIENDO (las
    /// paradas no acumulan elapsed) — mismo criterio que el tick del
    /// registro en main.rs.
    #[test]
    fn fase17b_tick_registry() {
        let mut reg = JukeboxRegistry::new();
        reg.insert((10, 20, 30), JukeboxState::insert(items::DISC_CAT));
        reg.insert(
            (40, 50, 60),
            JukeboxState {
                disc: items::DISC_STAL,
                playing: false,
                elapsed: 0.0,
            },
        );
        // Avanzar 240 s (4800 ticks) termina la de cat (240 s) y la
        // parada NO cambia.
        for _ in 0..4800 {
            for st in reg.values_mut() {
                tick_state(st);
            }
        }
        assert!(!reg[&(10, 20, 30)].playing);
        assert!(!reg[&(40, 50, 60)].playing);
        assert_eq!(reg[&(40, 50, 60)].elapsed, 0.0);
    }

    /// Fase 17B: `insert` arranca reproduciendo desde 0.
    #[test]
    fn fase17b_insert_state() {
        let st = JukeboxState::insert(items::DISC_11);
        assert_eq!(st.disc, items::DISC_11);
        assert!(st.playing);
        assert_eq!(st.elapsed, 0.0);
    }
}