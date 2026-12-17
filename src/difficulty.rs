//! Dificultad del mundo (mejora 2, 17-dic-2026; wiki Difficulty).
//!
//! Minecraft 1.0 tiene cuatro dificultades: Peaceful (Pacífico), Easy
//! (Fácil), Normal y Hard (Difícil). El clon nace en Normal (compatibilidad
//! con todos los guardados y tests previos). Reglas implementadas:
//!
//! - **Pacífico**: no aparecen mobs hostiles (spawn natural, Nether, End,
//!   spawners y slimes desactivados) y la hambruna no hace daño.
//! - **Daño de mobs** (contacto, flechas, bolas de fuego, explosiones):
//!   Fácil ×0.5 (redondeo hacia abajo, mínimo 1), Normal ×1, Difícil ×1.5
//!   (redondeo hacia abajo, mínimo 1), Pacífico 0.
//! - **Hambruna** (wiki Hunger § Starvation): Fácil se detiene en 10 HP,
//!   Normal en 1 HP y Difícil puede matar (0 HP); Pacífico no aplica daño.
//!
//! La dificultad se elige con el botón «Dificultad: …» de Opciones (cicla
//! Pacífico → Fácil → Normal → Difícil), por el comando IA `difficulty` y
//! se persiste en el guardado v23.

use crate::ai::normalize_name;

/// Las cuatro dificultades de Minecraft 1.0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

#[allow(dead_code)]
pub const ALL: [Difficulty; 4] = [
    Difficulty::Peaceful,
    Difficulty::Easy,
    Difficulty::Normal,
    Difficulty::Hard,
];

impl Difficulty {
    /// Token estable para el estado de la IA y el guardado.
    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Peaceful => "peaceful",
            Difficulty::Easy => "easy",
            Difficulty::Normal => "normal",
            Difficulty::Hard => "hard",
        }
    }

    /// Etiqueta visible en español para el menú de Opciones.
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Peaceful => "Pacífico",
            Difficulty::Easy => "Fácil",
            Difficulty::Normal => "Normal",
            Difficulty::Hard => "Difícil",
        }
    }

    /// Valor serializado estable (0..=3).
    pub fn to_u8(self) -> u8 {
        match self {
            Difficulty::Peaceful => 0,
            Difficulty::Easy => 1,
            Difficulty::Normal => 2,
            Difficulty::Hard => 3,
        }
    }

    /// Reconstruye la dificultad desde su valor serializado.
    pub fn from_u8(v: u8) -> Option<Difficulty> {
        match v {
            0 => Some(Difficulty::Peaceful),
            1 => Some(Difficulty::Easy),
            2 => Some(Difficulty::Normal),
            3 => Some(Difficulty::Hard),
            _ => None,
        }
    }

    /// Siguiente dificultad del ciclo del botón de Opciones.
    pub fn next(self) -> Difficulty {
        match self {
            Difficulty::Peaceful => Difficulty::Easy,
            Difficulty::Easy => Difficulty::Normal,
            Difficulty::Normal => Difficulty::Hard,
            Difficulty::Hard => Difficulty::Peaceful,
        }
    }

    /// Analiza tokens de comando/IA (español o inglés, insensible a mayúsculas).
    pub fn from_token(tok: &str) -> Option<Difficulty> {
        match normalize_name(tok).as_str() {
            // normalize_name descarta caracteres no ASCII: «Pacífico»
            // llega como "pacfico" y «Fácil» como "fcil"; se aceptan
            // ambas formas además de las sin tilde.
            "peaceful" | "pacifico" | "pacfico" | "p" | "0" => {
                Some(Difficulty::Peaceful)
            }
            "easy" | "facil" | "fcil" | "e" | "1" => Some(Difficulty::Easy),
            "normal" | "n" | "2" => Some(Difficulty::Normal),
            "hard" | "dificil" | "difcil" | "d" | "h" | "3" => Some(Difficulty::Hard),
            _ => None,
        }
    }

    /// Escala el daño infligido por un mob/jefe/proyectil/explosivo al
    /// jugador. Devuelve 0 en Pacífico.
    pub fn scale_mob_damage(self, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        match self {
            Difficulty::Peaceful => 0,
            Difficulty::Easy => (amount / 2).max(1),
            Difficulty::Normal => amount,
            Difficulty::Hard => ((amount * 3) / 2).max(1),
        }
    }

    /// ¿Aparecen y atacan mobs hostiles con esta dificultad?
    #[inline]
    pub fn hostile_mobs(self) -> bool {
        self != Difficulty::Peaceful
    }
}

impl Default for Difficulty {
    fn default() -> Self {
        Difficulty::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tokens() {
        for d in ALL {
            assert_eq!(Difficulty::from_u8(d.to_u8()), Some(d));
            assert_eq!(Difficulty::from_token(d.name()), Some(d));
        }
        assert_eq!(Difficulty::from_u8(4), None);
        assert_eq!(Difficulty::from_token("Pacífico"), Some(Difficulty::Peaceful));
        assert_eq!(Difficulty::from_token("FACIL"), Some(Difficulty::Easy));
        assert_eq!(Difficulty::from_token("Difícil"), Some(Difficulty::Hard));
        assert_eq!(Difficulty::from_token("nope"), None);
        assert_eq!(Difficulty::default(), Difficulty::Normal);
    }

    #[test]
    fn cycle_order_and_labels() {
        assert_eq!(Difficulty::Peaceful.next(), Difficulty::Easy);
        assert_eq!(Difficulty::Easy.next(), Difficulty::Normal);
        assert_eq!(Difficulty::Normal.next(), Difficulty::Hard);
        assert_eq!(Difficulty::Hard.next(), Difficulty::Peaceful);
        assert_eq!(Difficulty::Peaceful.label(), "Pacífico");
        assert_eq!(Difficulty::Hard.label(), "Difícil");
        assert!(!Difficulty::Peaceful.hostile_mobs());
        assert!(Difficulty::Easy.hostile_mobs());
        assert!(Difficulty::Hard.hostile_mobs());
    }

    #[test]
    fn mob_damage_scaling() {
        assert_eq!(Difficulty::Peaceful.scale_mob_damage(5), 0);
        assert_eq!(Difficulty::Easy.scale_mob_damage(5), 2);
        assert_eq!(Difficulty::Easy.scale_mob_damage(1), 1);
        assert_eq!(Difficulty::Normal.scale_mob_damage(5), 5);
        assert_eq!(Difficulty::Hard.scale_mob_damage(5), 7);
        assert_eq!(Difficulty::Hard.scale_mob_damage(1), 1);
        assert_eq!(Difficulty::Normal.scale_mob_damage(0), 0);
    }
}
