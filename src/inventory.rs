//! Inventario del jugador (Fase 4 del roadmap; wiki Inventory).
//!
//! Modelo fiel a Java 1.0: 36 ranuras — 9 de hotbar (índices 0..8, las que
//! muestra la barra inferior) + 27 de inventario principal (9..35). Los
//! ítems se apilan hasta 64 por ranura. La lógica de clics es pura y
//! testeable sin OpenGL:
//!
//! - Clic izquierdo en ranura vacía con cursor vacío: coge la pila entera.
//! - Clic izquierdo en ranura con el cursor vacío: deja todo el cursor.
//! - Clic izquierdo con la misma pila: fusiona hasta 64.
//! - Clic izquierdo con otro ítem: las intercambia (wiki Inventory).
//! - Clic derecho con cursor vacío: coge la MITAD hacia arriba
//!   (⌈n/2⌉; el ejemplo de la wiki: de 7 coges 4 y dejan 3).
//! - Clic derecho con el cursor: coloca 1 unidad.

use crate::blocks;
use crate::items;

/// Total de ranuras del inventario (wiki Inventory).
pub const SLOTS: usize = 36;
/// Ranuras de la hotbar (barra inferior, teclas 1-9).
pub const HOTBAR_SLOTS: usize = 9;

/// Contenido de una ranura. `item == 0` (AIR) = ranura vacía.
/// `dur` = durabilidad restante de una herramienta (Fase 6; wiki
/// Durability); 0 en ítems que no son herramientas.
/// `ench` = paquete de encantamientos (Fase 15A; wiki Enchanting: 3
/// bits por tipo en u64, ver [`crate::enchant`]); 0 = ítem sin encantar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Slot {
    pub item: u16,
    pub count: u8,
    pub dur: u16,
    pub ench: u64,
}

impl Slot {
    pub const EMPTY: Slot = Slot { item: 0, count: 0, dur: 0, ench: 0 };

    /// Ranura con `count` unidades de `item`. Las herramientas se crean
    /// con su durabilidad máxima (wiki Durability); el resto, dur=0.
    /// Los ítems nuevos se crean SIN encantar (ench=0); los encantados
    /// se construyen con [`Slot::enchanted`].
    pub fn of(item: u16, count: u8) -> Slot {
        Slot {
            item,
            count,
            dur: items::max_durability(item),
            ench: 0,
        }
    }

    /// Ranura de una herramienta ENCANTADA (Fase 15A): durabilidad
    /// máxima + paquete `ench`.
    pub fn enchanted(item: u16, count: u8, ench: u64) -> Slot {
        Slot {
            item,
            count,
            dur: items::max_durability(item),
            ench,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.item == 0 || self.count == 0
    }

    /// ¿Es una herramienta? (wiki Tool).
    #[inline]
    pub fn is_tool(&self) -> bool {
        items::is_tool(self.item)
    }
}

/// Inventario completo: 36 ranuras + la pila que "lleva el ratón" en la UI.
#[derive(Clone, Debug)]
pub struct Inventory {
    pub slots: [Slot; SLOTS],
    /// Pila sostenida por el cursor en la pantalla de inventario.
    pub cursor: Slot,
}

impl Inventory {
    /// Inventario vacío (un mundo de supervivencia nuevo empieza vacío,
    /// fiel a Java 1.0).
    pub fn new() -> Inventory {
        Inventory {
            slots: [Slot::EMPTY; SLOTS],
            cursor: Slot::EMPTY,
        }
    }

    /// Hotbar por defecto: los 9 bloques clásicos ×64. Se usa al migrar
    /// guardados legacy (formato v2) y como inventario de creativo.
    pub fn default_hotbar(&mut self) {
        for (i, &b) in blocks::HOTBAR.iter().enumerate() {
            self.slots[i] = Slot::of(b as u16, items::MAX_STACK);
        }
    }

    #[inline]
    pub fn get(&self, i: usize) -> Slot {
        self.slots.get(i).copied().unwrap_or(Slot::EMPTY)
    }

    /// ¿El inventario está completamente vacío (sin cursor)?
    pub fn is_empty(&self) -> bool {
        self.cursor.is_empty() && self.slots.iter().all(|s| s.is_empty())
    }

    /// Añade `count` unidades de `item` (primera pasada: fusiona en pilas
    /// parciales existentes; segunda: ranuras vacías). Devuelve las unidades
    /// que NO caben. Las herramientas no se apilan (max_stack = 1): cada
    /// unidad ocupa una ranura con su durabilidad máxima (wiki Durability).
    pub fn add(&mut self, item: u16, count: u8) -> u8 {
        if item == 0 || count == 0 {
            return count;
        }
        let max = items::max_stack(item);
        let mut left = count;
        // Fusión en pilas parciales del mismo ítem (las herramientas, con
        // max 1, nunca fusionan).
        for s in self.slots.iter_mut() {
            if left == 0 {
                break;
            }
            if !s.is_empty() && s.item == item && s.count < max {
                let space = max - s.count;
                let take = space.min(left);
                s.count += take;
                left -= take;
            }
        }
        // Ranuras vacías.
        if left > 0 {
            for s in self.slots.iter_mut() {
                if left == 0 {
                    break;
                }
                if s.is_empty() {
                    let take = (left as u16).min(max as u16) as u8;
                    *s = Slot::of(item, take);
                    left -= take;
                }
            }
        }
        left
    }

    /// Añade una ranura completa al inventario conservando su
    /// durabilidad (Fase 6): las herramientas van a una ranura libre con
    /// su `dur` actual (no se funden); el resto se apila normalmente.
    /// Devuelve las unidades que no caben.
    pub fn add_slot(&mut self, slot: Slot) -> u8 {
        if slot.is_empty() {
            return 0;
        }
        if slot.is_tool() {
            // Una herramienta por ranura, con su durabilidad conservada.
            for s in self.slots.iter_mut() {
                if s.is_empty() {
                    *s = slot;
                    return 0;
                }
            }
            return slot.count; // inventario lleno de ranuras ocupadas.
        }
        self.add(slot.item, slot.count)
    }

    /// Quita hasta `n` unidades de la ranura `i`. Devuelve las quitadas.
    pub fn remove(&mut self, i: usize, n: u8) -> u8 {
        match self.slots.get_mut(i) {
            Some(s) if !s.is_empty() => {
                let take = n.min(s.count);
                s.count -= take;
                if s.count == 0 {
                    *s = Slot::EMPTY;
                }
                take
            }
            _ => 0,
        }
    }

    /// Quita hasta `n` unidades de `item` de cualquier ranura (para las
    /// recetas de fabricación). Devuelve las unidades realmente quitadas.
    pub fn remove_item(&mut self, item: u16, n: u8) -> u8 {
        let mut left = n;
        for s in self.slots.iter_mut() {
            if left == 0 {
                break;
            }
            if !s.is_empty() && s.item == item {
                let take = left.min(s.count);
                s.count -= take;
                left -= take;
                if s.count == 0 {
                    *s = Slot::EMPTY;
                }
            }
        }
        n - left
    }

    /// Total de unidades de `item` en todo el inventario.
    pub fn count_of(&self, item: u16) -> u32 {
        self.slots
            .iter()
            .filter(|s| !s.is_empty() && s.item == item)
            .map(|s| s.count as u32)
            .sum()
    }

    /// Ranura de la hotbar seleccionada (0..HOTBAR_SLOTS).
    #[inline]
    pub fn selected(&self, slot: usize) -> Slot {
        self.get(slot % HOTBAR_SLOTS)
    }

    /// Clic izquierdo en la ranura `i` (wiki Inventory): coge, deja,
    /// fusiona o intercambia.
    pub fn click_left(&mut self, i: usize) {
        if i < SLOTS {
            click_left_slot(&mut self.slots, &mut self.cursor, i);
        }
    }

    /// Clic derecho en la ranura `i` (wiki Inventory): con el cursor vacío
    /// coge la mitad hacia arriba (⌈n/2⌉); con el cursor, coloca 1.
    pub fn click_right(&mut self, i: usize) {
        if i < SLOTS {
            click_right_slot(&mut self.slots, &mut self.cursor, i);
        }
    }

    /// Devuelve la pila del cursor al inventario (al cerrar la pantalla),
    /// conservando la durabilidad de las herramientas (Fase 6). Devuelve
    /// las unidades que no cupieron (el llamador las tira al suelo como
    /// drop, como haría el juego).
    pub fn return_cursor(&mut self) -> u8 {
        if self.cursor.is_empty() {
            return 0;
        }
        let left = self.add_slot(self.cursor);
        self.cursor = Slot::EMPTY;
        left
    }
}

/// Clic izquierdo en la ranura `i` de cualquier conjunto de ranuras
/// (inventario o rejilla de fabricación): coge, deja, fusiona o
/// intercambia con la pila del cursor.
pub fn click_left_slot(slots: &mut [Slot], cursor: &mut Slot, i: usize) {
    let Some(slot) = slots.get_mut(i) else {
        return;
    };
    if cursor.is_empty() {
        // Coger la pila entera.
        if !slot.is_empty() {
            *cursor = *slot;
            *slot = Slot::EMPTY;
        }
    } else if slot.is_empty() {
        // Dejar todo el cursor.
        *slot = *cursor;
        *cursor = Slot::EMPTY;
    } else if slot.item == cursor.item {
        // Fusionar hasta el máximo (64).
        let max = items::max_stack(slot.item);
        let total = slot.count as u16 + cursor.count as u16;
        if total <= max as u16 {
            slot.count = total as u8;
            *cursor = Slot::EMPTY;
        } else {
            slot.count = max;
            cursor.count = (total - max as u16) as u8;
        }
    } else {
        // Intercambio (wiki: clic en ranura ocupada con otro ítem).
        std::mem::swap(slot, cursor);
    }
}

/// Clic derecho en la ranura `i` de cualquier conjunto de ranuras: con el
/// cursor vacío coge la mitad hacia arriba (⌈n/2⌉); con el cursor, coloca
/// 1 unidad.
pub fn click_right_slot(slots: &mut [Slot], cursor: &mut Slot, i: usize) {
    let Some(slot) = slots.get_mut(i) else {
        return;
    };
    if cursor.is_empty() {
        if !slot.is_empty() {
            // Ejemplo de la wiki: de una pila de 7, coges 4 y dejan 3.
            let take = ((slot.count as u16 + 1) / 2) as u8;
            *cursor = Slot {
                item: slot.item,
                count: take,
                dur: slot.dur,
            ench: 0,
            };
            slot.count -= take;
            if slot.count == 0 {
                *slot = Slot::EMPTY;
            }
        }
    } else {
        // Colocar 1 unidad (en ranura vacía o del mismo ítem con hueco).
        let max = items::max_stack(cursor.item);
        if slot.is_empty() {
            *slot = Slot {
                item: cursor.item,
                count: 1,
                dur: cursor.dur,
            ench: 0,
            };
            cursor.count -= 1;
        } else if slot.item == cursor.item && slot.count < max {
            slot.count += 1;
            cursor.count -= 1;
        }
        if cursor.count == 0 {
            *cursor = Slot::EMPTY;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_inventory_is_empty() {
        let inv = Inventory::new();
        assert!(inv.is_empty());
        assert!(inv.get(0).is_empty());
        assert!(inv.get(35).is_empty());
    }

    #[test]
    fn add_stacks_up_to_64_then_overflows() {
        let mut inv = Inventory::new();
        // 100 dirt: 64 en la ranura 0 + 36 en la ranura 1.
        let left = inv.add(blocks::DIRT as u16, 100);
        assert_eq!(left, 0);
        assert_eq!(inv.get(0), Slot { item: blocks::DIRT as u16, count: 64, dur: 0, ench: 0 });
        assert_eq!(inv.get(1), Slot { item: blocks::DIRT as u16, count: 36, dur: 0, ench: 0 });
        // Más dirt fusiona primero en la pila parcial (36 -> 64).
        inv.add(blocks::DIRT as u16, 28);
        assert_eq!(inv.get(1).count, 64);
        // El resto va a ranuras vacías: 200 = 64+64+64+8 en las ranuras 2..5.
        let left = inv.add(blocks::DIRT as u16, 200);
        assert_eq!(left, 0);
        assert_eq!(inv.count_of(blocks::DIRT as u16), 64 * 5 + 8);
        // Desbordamiento real: inventario lleno (todo al máximo).
        let mut full = Inventory::new();
        for s in full.slots.iter_mut() {
            *s = Slot { item: blocks::STONE as u16, count: 64, dur: 0, ench: 0 };
        }
        let left = full.add(blocks::STONE as u16, 10);
        assert_eq!(left, 10, "sin hueco ni fusión posible, todo sobra");
        let left = full.add(blocks::DIRT as u16, 5);
        assert_eq!(left, 5, "sin ranuras vacías, todo sobra");
    }

    #[test]
    fn click_left_pick_place_merge_swap() {
        let mut inv = Inventory::new();
        inv.slots[0] = Slot { item: blocks::DIRT as u16, count: 10, dur: 0, ench: 0 };
        // Clic izq: coge los 10.
        inv.click_left(0);
        assert!(inv.get(0).is_empty());
        assert_eq!(inv.cursor, Slot { item: blocks::DIRT as u16, count: 10, dur: 0, ench: 0 });
        // Clic izq en ranura vacía: los deja.
        inv.click_left(5);
        assert!(inv.cursor.is_empty());
        assert_eq!(inv.get(5).count, 10);
        // Clic izq en ocupada con otro ítem: intercambio.
        inv.slots[9] = Slot { item: blocks::STONE as u16, count: 3, dur: 0, ench: 0 };
        inv.slots[10] = Slot { item: blocks::DIRT as u16, count: 10, dur: 0, ench: 0 };
        inv.click_left(10); // cursor = 10 dirt
        inv.click_left(9); // intercambio: cursor = 3 stone, ranura 9 = 10 dirt
        assert_eq!(inv.cursor, Slot { item: blocks::STONE as u16, count: 3, dur: 0, ench: 0 });
        assert_eq!(inv.get(9), Slot { item: blocks::DIRT as u16, count: 10, dur: 0, ench: 0 });
        // Fusión: misma pila hasta 64.
        inv.click_left(9); // cursor vacío -> coge 10 dirt
        inv.slots[11] = Slot { item: blocks::DIRT as u16, count: 60, dur: 0, ench: 0 };
        inv.click_left(11); // 10 + 60 = 70 > 64 -> ranura 64, cursor 6
        assert_eq!(inv.get(11).count, 64);
        assert_eq!(inv.cursor.count, 6);
    }

    #[test]
    fn click_right_halves_stack_wiki_example() {
        let mut inv = Inventory::new();
        // Ejemplo literal de la wiki: "de un montón de 7, coges 4 y dejan 3".
        inv.slots[0] = Slot { item: blocks::COBBLESTONE as u16, count: 7, dur: 0, ench: 0 };
        inv.click_right(0);
        assert_eq!(inv.cursor, Slot { item: blocks::COBBLESTONE as u16, count: 4, dur: 0, ench: 0 });
        assert_eq!(inv.get(0).count, 3);
        // par: 6 -> coges 3.
        inv.slots[1] = Slot { item: blocks::COBBLESTONE as u16, count: 6, dur: 0, ench: 0 };
        inv.click_right(1);
        assert_eq!(inv.cursor, Slot { item: blocks::COBBLESTONE as u16, count: 3, dur: 0, ench: 0 });
        // Con cursor: colocar 1 unidad en ranura vacía.
        inv.click_right(20);
        assert_eq!(inv.get(20), Slot { item: blocks::COBBLESTONE as u16, count: 1, dur: 0, ench: 0 });
        assert_eq!(inv.cursor.count, 2);
        // Colocar 1 en pila del mismo ítem con hueco.
        inv.slots[21] = Slot { item: blocks::COBBLESTONE as u16, count: 5, dur: 0, ench: 0 };
        inv.click_right(21);
        assert_eq!(inv.get(21).count, 6);
        assert_eq!(inv.cursor.count, 1);
        // Agotar el cursor lo vacía.
        inv.click_right(21);
        assert!(inv.cursor.is_empty());
        // Ranura de OTRO ítem: no hace nada.
        inv.cursor = Slot { item: blocks::SAND as u16, count: 2, dur: 0, ench: 0 };
        inv.slots[22] = Slot { item: blocks::STONE as u16, count: 1, dur: 0, ench: 0 };
        inv.click_right(22);
        assert_eq!(inv.get(22).count, 1);
        assert_eq!(inv.cursor.count, 2);
    }

    #[test]
    fn return_cursor_puts_stack_back_or_reports_leftover() {
        let mut inv = Inventory::new();
        inv.cursor = Slot { item: blocks::DIRT as u16, count: 12, dur: 0, ench: 0 };
        inv.slots[3] = Slot { item: blocks::DIRT as u16, count: 50, dur: 0, ench: 0 };
        let left = inv.return_cursor();
        assert_eq!(left, 0);
        assert_eq!(inv.get(3).count, 62, "fusiona con la pila parcial");
        assert!(inv.cursor.is_empty());
        // Inventario lleno del mismo ítem del cursor: todo sobra.
        let mut full = Inventory::new();
        for s in full.slots.iter_mut() {
            *s = Slot { item: blocks::DIRT as u16, count: 64, dur: 0, ench: 0 };
        }
        full.cursor = Slot { item: blocks::DIRT as u16, count: 5, dur: 0, ench: 0 };
        assert_eq!(full.return_cursor(), 5, "todo sobra");
    }

    #[test]
    fn default_hotbar_fills_nine_slots() {
        let mut inv = Inventory::new();
        inv.default_hotbar();
        for (i, &b) in blocks::HOTBAR.iter().enumerate() {
            assert_eq!(inv.get(i).item, b as u16);
            assert_eq!(inv.get(i).count, 64);
        }
        assert!(inv.get(9).is_empty(), "el inventario principal sigue vacío");
    }

    #[test]
    fn remove_takes_and_empties() {
        let mut inv = Inventory::new();
        inv.add(blocks::SAND as u16, 10);
        assert_eq!(inv.remove(0, 4), 4);
        assert_eq!(inv.get(0).count, 6);
        assert_eq!(inv.remove(0, 100), 6);
        assert!(inv.get(0).is_empty());
        assert_eq!(inv.remove(35, 1), 0);
    }

    // --- Fase 6: herramientas en el inventario ---

    #[test]
    fn tools_get_full_durability_and_never_stack() {
        let mut inv = Inventory::new();
        // Una herramienta: ranura con durabilidad máxima (wiki Durability).
        let left = inv.add(items::WOODEN_PICKAXE, 1);
        assert_eq!(left, 0);
        assert_eq!(inv.get(0).item, items::WOODEN_PICKAXE);
        assert_eq!(inv.get(0).count, 1);
        assert_eq!(inv.get(0).dur, 59);
        // Tres herramientas: NO se apilan, una ranura cada una.
        inv.add(items::STONE_AXE, 3);
        assert_eq!(inv.get(1).item, items::STONE_AXE);
        assert_eq!(inv.get(1).dur, 131);
        assert_eq!(inv.get(2).item, items::STONE_AXE);
        assert_eq!(inv.get(3).item, items::STONE_AXE);
        assert_eq!(inv.count_of(items::STONE_AXE), 3);
        // Los ítems normales sí se apilan (y con dur 0).
        inv.add(blocks::DIRT as u16, 10);
        let s = inv.get(4);
        assert_eq!(s.item, blocks::DIRT as u16);
        assert_eq!(s.count, 10);
        assert_eq!(s.dur, 0);
    }

    #[test]
    fn add_slot_preserves_tool_durability() {
        let mut inv = Inventory::new();
        // Herramienta desgastada suelta y recogida: conserva su dur.
        let damaged = Slot { item: items::IRON_SHOVEL, count: 1, dur: 120, ench: 0 };
        assert_eq!(inv.add_slot(damaged), 0);
        assert_eq!(inv.get(0), damaged);
        // Otra herramienta igual: otra ranura (no se apilan).
        let damaged2 = Slot { item: items::IRON_SHOVEL, count: 1, dur: 3, ench: 0 };
        assert_eq!(inv.add_slot(damaged2), 0);
        assert_eq!(inv.get(1), damaged2);
        // Ítem normal: se apila como add.
        let dirt = Slot { item: blocks::DIRT as u16, count: 5, dur: 0, ench: 0 };
        assert_eq!(inv.add_slot(dirt), 0);
        assert_eq!(inv.count_of(blocks::DIRT as u16), 5);
        // Inventario lleno de herramientas distintas: sobra.
        let mut full = Inventory::new();
        for (i, s) in full.slots.iter_mut().enumerate() {
            *s = Slot { item: items::WOODEN_SWORD, count: 1, dur: 10 + i as u16, ench: 0 };
        }
        let extra = Slot { item: items::WOODEN_SWORD, count: 1, dur: 7, ench: 0 };
        assert_eq!(full.add_slot(extra), 1, "sin ranura libre, la herramienta sobra");
    }

    #[test]
    fn click_moves_preserve_durability() {
        let mut inv = Inventory::new();
        let pick = Slot { item: items::WOODEN_PICKAXE, count: 1, dur: 30, ench: 0 };
        inv.slots[0] = pick;
        // Clic izq: coge la herramienta entera conservando su dur.
        inv.click_left(0);
        assert_eq!(inv.cursor, pick);
        // Clic der sobre ranura vacía: coloca 1 con su dur.
        inv.click_right(5);
        assert_eq!(inv.get(5), pick);
        assert!(inv.cursor.is_empty());
        // Herramienta en el cursor sobre OTRA herramienta: no se apilan
        // (wiki: Stackable No) — nada cambia.
        inv.cursor = pick;
        inv.slots[6] = pick;
        inv.click_left(6); // misma pila: fusión imposible (max 1).
        assert_eq!(inv.get(6), pick);
        assert_eq!(inv.cursor, pick);
    }
}
