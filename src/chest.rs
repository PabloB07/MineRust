//! Contenedores de almacenamiento (Fase 12C): 27 ranuras para el cofre
//! suelto y la vagoneta con cofre.
//!
//! Wiki: [Chest], [Minecart with Chest] (`.wiki_research/*_2011.wiki`,
//! revisiones de noviembre de 2011).
//!
//! - Un cofre individual guarda hasta 27 stacks (wiki Chest: "A single
//!   chest can store up to 27 stacks of Items or Blocks"). El cofre grande
//!   (dos adyacentes, 54 ranuras) queda FUERA de alcance: cada cofre es un
//!   contenedor independiente de 27 ranuras (simplificación documentada).
//! - Al romper un cofre/vagoneta con cofre se suelta TODO su contenido
//!   (wiki Chest: "Destruction of a chest containing items will drop all of
//!   its contents in the surrounding area").
//! - La vagoneta con cofre NO se puede montar y su clic derecho abre la
//!   misma interfaz que un cofre (wiki Minecart with Chest: "they cannot be
//!   ridden in ... right click it ... an interface the same as a Chest's").
//! - La física de la vagoneta con cofre es idéntica a la de una vacía
//!   (wiki Minecart with Chest §Physics), independientemente del contenido.

use crate::drops::DropManager;
use crate::inventory::Slot;
use macroquad::math::Vec3;

/// Nº de ranuras de un cofre (wiki Chest: 27 stacks).
pub const CHEST_SLOTS: usize = 27;

/// Contenedor de 27 ranuras (mismo formato de ranura que el inventario).
pub type ChestSlots = [Slot; CHEST_SLOTS];

/// Contenedor vacío.
#[inline]
pub fn empty() -> ChestSlots {
    [Slot::EMPTY; CHEST_SLOTS]
}

/// Registro de cofres SUELTOS indexado por la posición del bloque (mismo
/// patrón que el `FurnaceRegistry` de hornos). BTreeMap para orden
/// determinista (guardado + volcados de la IA). Vive en `Boot.chests`.
pub type ChestRegistry = std::collections::BTreeMap<(i32, i32, i32), ChestSlots>;

/// Qué contenedor de cofre tiene abierto la GUI de 27 ranuras (Fase 12C;
/// `Boot.open_chest`). Wiki: la vagoneta con cofre muestra "an interface
/// the same as a Chest's", así que ambas comparten [`Screen::Chest`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChestOpen {
    /// Bloque de cofre suelto en la posición dada.
    Block((i32, i32, i32)),
    /// Vagoneta con cofre (id de la vagoneta).
    Cart(u32),
}

/// ¿El contenedor tiene algo? (para saber si hay contenido que soltar).
/// Acepta cualquier porción de ranuras (`&[Slot]`), no sólo el array
/// completo de 27.
#[inline]
pub fn is_empty(slots: &[Slot]) -> bool {
    slots.iter().all(|s| s.is_empty())
}

/// Suelta el contenido de un contenedor como ítems tirados en `pos` (wiki
/// Chest: al romperlo se suelta todo el contenido). Conserva la
/// durabilidad de las herramientas (`spawn_with_dur`).
pub fn drop_contents(drops: &mut DropManager, pos: Vec3, slots: &ChestSlots) {
    for &s in slots.iter() {
        if !s.is_empty() {
            drops.spawn_with_dur(pos, s.item, s.count, s.dur);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;

    #[test]
    fn empty_chest_is_all_empty() {
        let c = empty();
        assert_eq!(c.len(), CHEST_SLOTS);
        assert!(is_empty(&c));
        assert!(c.iter().all(|s| s.is_empty()));
    }

    #[test]
    fn drop_contents_spawns_only_non_empty_slots() {
        let mut drops = DropManager::new();
        let mut slots = empty();
        slots[0] = Slot::of(blocks::DIRT as u16, 5);
        slots[13] = Slot::of(100, 1); // carbón (no-bloque)
        slots[26] = Slot::of(blocks::STONE as u16, 64);
        assert!(!is_empty(&slots));
        drop_contents(&mut drops, macroquad::math::vec3(1.0, 2.0, 3.0), &slots);
        // Solo 3 ranuras no vacías -> 3 drops.
        assert_eq!(drops.drops.len(), 3);
        assert_eq!(drops.drops[0].item, blocks::DIRT as u16);
        assert_eq!(drops.drops[0].count, 5);
        assert_eq!(drops.drops[1].item, 100);
        assert_eq!(drops.drops[2].count, 64);
    }

    #[test]
    fn drop_contents_of_empty_chest_spawns_nothing() {
        let mut drops = DropManager::new();
        let slots = empty();
        drop_contents(&mut drops, macroquad::math::vec3(0.0, 0.0, 0.0), &slots);
        assert_eq!(drops.drops.len(), 0);
    }
}