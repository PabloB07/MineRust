//! Hornos y fundición (Fase 7 del roadmap).
//! Wiki: [Furnace](https://minecraft.wiki/w/Furnace),
//! [Smelting](https://minecraft.wiki/w/Smelting), [Fuel](https://minecraft.wiki/w/Fuel)
//!
//! Lógica pura (testeable sin GL): recetas de fundición, valores de
//! combustible y la máquina de estados por tick de un horno.
//!
//! Comportamiento 1.0 (wiki Smelting § Furnace):
//! - El horno funde 1 ítem cada 200 ticks de juego (10 s; 20 ticks/s).
//! - El combustible se consume INMEDIATAMENTE al empezar el procesado y
//!   sigue quemándose hasta agotarse AUNQUE la ranura de entrada se quede
//!   vacía ("a piece of coal burns for 80 seconds and can process eight
//!   items, but ... the coal still continues burning for the full 80
//!   seconds").
//! - Al agotarse la llama: si hay entrada fundible y combustible en la
//!   la ranura, se consume la siguiente unidad al instante ("another one
//!   is taken from the fuel slot, and the gauge resets"); si el combustible
//!   se agota a mitad de ítem, el progreso se REINICIA — el retroceso
//!   "a doble velocidad" es de 14w04a (Java 1.8) y el "pausa en vez de
//!   reiniciar" de 14w02a; en 1.0 se reinicia.
//! - Salida llena (pila completa o ítem distinto al que produce la entrada
//!   actual): el procesado se PAUSA pero el combustible sigue quemándose;
//!   al agotarse la llama no se consume combustible nuevo hasta que la
//!   salida se despeje.
//! - Cambiar el ítem de entrada reinicia el progreso (el horno procesa un
//!   ítem a la vez).
//! - Al romper el horno se sueltan sus contenidos y la llama en curso se
//!   pierde (wiki Smelting: "the currently burning fuel item is lost").
//!   La gestión de drops vive en main.rs (`drop_furnace_contents`).

use crate::blocks;
use crate::inventory::Slot;
use crate::items;

/// Milisegundos por tick de juego (Minecraft: 20 ticks/s = 50 ms/tick).
/// La acumulación de `dt` se hace en ENTEROS (ms) para evitar la deriva de
/// punto flotante del acumulador en f32 (ver `crate::tick_furnaces`).
pub const TICK_MS: u32 = 50;
/// Ticks para fundir 1 ítem (wiki Smelting: "10 seconds (200 in-game
/// ticks)").
pub const SMELT_TICKS: u32 = 200;

/// Índice de ranura: ítem a fundir (arriba a la izquierda).
pub const SLOT_INPUT: usize = 0;
/// Índice de ranura: combustible (abajo a la izquierda).
pub const SLOT_FUEL: usize = 1;
/// Índice de ranura: resultado (derecha).
pub const SLOT_OUTPUT: usize = 2;

/// Registro de hornos del mundo: posición del bloque -> estado.
/// `BTreeMap` para un orden determinista (guardado y volcados de la IA).
pub type FurnaceRegistry = std::collections::BTreeMap<(i32, i32, i32), FurnaceState>;

/// Estado de un horno (una instancia por posición de bloque).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FurnaceState {
    /// Ranuras [entrada, combustible, salida].
    pub slots: [Slot; 3],
    /// Ticks de llama restantes del combustible en curso.
    pub burn: u32,
    /// Ticks de quemado del combustible que arde (denominador de la
    /// medida de la llama en la GUI).
    pub burn_max: u32,
    /// Progreso de fundición del ítem actual, [0, SMELT_TICKS).
    pub cook: u32,
    /// Ítem de entrada para el que se acumula `cook` (al cambiar reinicia).
    pub cook_item: u16,
}

impl FurnaceState {
    /// Horno vacío y apagado.
    pub fn new() -> FurnaceState {
        FurnaceState {
            slots: [Slot::EMPTY; 3],
            burn: 0,
            burn_max: 0,
            cook: 0,
            cook_item: 0,
        }
    }

    /// ¿Hay llama (combustible en curso)?
    #[inline]
    pub fn is_burning(&self) -> bool {
        self.burn > 0
    }

    /// ¿La entrada actual es fundible y la salida puede aceptarla?
    /// (wiki Smelting: la salida llena —pila completa o ítem distinto—
    /// pausa el procesado).
    fn can_smelt(&self) -> bool {
        let input = self.slots[SLOT_INPUT];
        if input.is_empty() {
            return false;
        }
        let Some(out) = smelt_result(input.item) else {
            return false;
        };
        let o = self.slots[SLOT_OUTPUT];
        o.is_empty() || (o.item == out && o.count < items::max_stack(out))
    }

    /// Avanza UN tick de juego con las reglas 1.0 de arriba.
    ///
    /// Orden por tick: (1) cambiar la entrada reinicia el progreso;
    /// (2) la llama se consume por ticks (sigue quemándose aunque la
    /// entrada se quede vacía); (3) si la llama se apagó, se intenta
    /// consumir combustible nuevo INMEDIATAMENTE ("a fuel item is
    /// consumed immediately, filling the fuel gauge"); (4) el progreso
    /// avanza si había llama este tick o se acaba de consumir
    /// combustible (así el carbón procesa exactamente 8 ítems:
    /// 8 × 200 = 1600 ticks de llama); (5) SOLO entonces, si la llama
    /// murió sin combustible disponible y hay progreso a medias, 1.0 lo
    /// REINICIA (el retroceso "a doble velocidad" es de 14w04a). El
    /// orden 4→5 es crucial: en el tick en que el 8º ítem completa y la
    /// llama se agota, el ítem completa PRIMERO.
    ///
    /// Devuelve el ítem JUSTO COMPLETADO (Si Some) — Fase 17D: el
    /// wrapper de registro lo reporta al disparador de logros
    /// (Acquire Hardware con IRON_INGOT; ROADMAP 17D §2).
    pub fn tick(&mut self) -> Option<u16> {
        let mut completed: Option<u16> = None;
        // (1) Cambiar el ítem de entrada reinicia el progreso.
        let input_item = self.slots[SLOT_INPUT].item;
        if input_item != self.cook_item {
            self.cook = 0;
            self.cook_item = input_item;
        }
        // (2) La llama se consume por ticks; sigue quemándose aunque la
        // entrada se quede vacía (wiki: el carbón quema sus 80 s completas).
        let had_flame = self.burn > 0;
        if had_flame {
            self.burn -= 1;
        }
        // (3) Llama apagada: combustible nuevo se consume al instante.
        // El tick de arranque ya consume 1 tick de llama (`saturating_sub`),
        // así el carbón (1600 t) procesa EXACTAMENTE 8 ítems.
        let mut started_fuel = false;
        if self.burn == 0 && self.can_smelt() {
            let fuel = self.slots[SLOT_FUEL];
            let t = fuel_ticks(fuel.item);
            if t > 0 {
                self.slots[SLOT_FUEL].count -= 1;
                if self.slots[SLOT_FUEL].count == 0 {
                    // Fase 11 (wiki Lava): el cubo de lava quema 100
                    // ítems y consume "both the lava and the bucket"
                    // (comportamiento de la época 1.0; la devolución del
                    // cubo vacío llegó después). Los cubos no se apilan
                    // (count 1 -> 0 -> EMPTY).
                    self.slots[SLOT_FUEL] = Slot::EMPTY;
                }
                self.burn = t;
                self.burn_max = t;
                self.burn = self.burn.saturating_sub(1);
                started_fuel = true;
            }
        }
        // (4) Progreso: con llama este tick o combustible recién consumido.
        if (had_flame || started_fuel) && self.can_smelt() {
            self.cook += 1;
            if self.cook >= SMELT_TICKS {
                self.cook = 0;
                // Se consume 1 de entrada y se produce 1 de salida.
                let input = &mut self.slots[SLOT_INPUT];
                input.count -= 1;
                if input.count == 0 {
                    *input = Slot::EMPTY;
                }
                if let Some(out) = smelt_result(input_item) {
                    let o = &mut self.slots[SLOT_OUTPUT];
                    if o.is_empty() {
                        *o = Slot {
                            item: out,
                            count: 1,
                            dur: 0,
                        ench: 0,
                        };
                    } else {
                        o.count += 1;
                    }
                    completed = Some(out);
                }
            }
        }
        // (5) 1.0: llama apagada SIN combustible disponible y con
        // progreso a medias -> el progreso se REINICIA. Si `can_smelt`
        // es falso (p. ej. salida llena) el progreso se CONSERVA (pausa).
        if self.burn == 0 && self.can_smelt() && self.cook > 0 {
            self.cook = 0;
        }
        completed
    }
}

/// Receta de fundición de un ítem (wiki Smelting; alcance 1.0): el mineral
/// de hierro se funde a lingote, la arena a vidrio y el adoquín a piedra.
/// Fase 9 (wiki Smelting): las carnes crudas se cocinan en el horno —
/// Raw Porkchop→Cooked Porkchop, Raw Beef→Steak, Raw Chicken→Cooked
/// Chicken (200 ticks cada una, como el resto). (El mineral de carbón y
/// el de diamante NO se fundían en 1.0 — wiki de la época.) Fase 12
/// (wiki Redstone Dust §Smelting): el mineral de redstone se funde en 1
/// polvo de redstone ("It can be smelted into a single Redstone Dust").
pub fn smelt_result(item: u16) -> Option<u16> {
    match item {
        x if x == blocks::IRON_ORE as u16 => Some(items::IRON_INGOT),
        x if x == blocks::SAND as u16 => Some(blocks::GLASS as u16),
        x if x == blocks::COBBLESTONE as u16 => Some(blocks::STONE as u16),
        // Carnes (Fase 9; wiki Smelting).
        x if x == items::RAW_PORKCHOP => Some(items::COOKED_PORKCHOP),
        x if x == items::RAW_BEEF => Some(items::STEAK),
        x if x == items::RAW_CHICKEN => Some(items::COOKED_CHICKEN),
        // Mineral de redstone (Fase 12; wiki Redstone Dust §Smelting).
        x if x == blocks::REDSTONE_ORE as u16 => Some(items::REDSTONE),
        // Mineral de oro (Fase 12B; wiki Gold Ore: "Gold ore can be
        // smelted in a furnace to create Gold Ingots").
        x if x == blocks::GOLD_ORE as u16 => Some(items::GOLD_INGOT),
        // Pescado crudo (Fase 18C; wiki Cooked_Fish_2011: «obtained
        // when raw fish is cooked in a furnace»; Raw_Fish_2011:
        // cookable=Yes).
        x if x == items::RAW_FISH => Some(items::COOKED_FISH),
        // Cactus (Fase 22A; wiki Cactus_2011: «Cook the cactus in a
        // furnace to make cactus green dye») — el ítem del cactus es
        // 303 (bloque 166 ≥ 143 → forma de ítem). OA=1 (la wiki no da
        // cantidad → relleno documentado en ROADMAP 22A §2).
        x if x == items::CACTUS => Some(items::CACTUS_GREEN),
        // Fase 23 (wiki Clay / Brick): la bola de arcilla se funde en
        // un ladrillo.
        x if x == items::CLAY_BALL => Some(items::BRICK),
        _ => None,
    }
}

/// Ticks que arde 1 unidad de combustible (wiki Smelting § Fuel; valores
/// estables desde 1.0): Carbón 1600 ticks = 8 ítems (80 s); tablones de
/// roble 300 ticks = 1.5 ítems; palo 100 ticks = 0.5 ítems. (El cubo de
/// lava —20000 ticks = 100 ítems— llega en la Fase 11.) 0 = no quema.
pub fn fuel_ticks(item: u16) -> u32 {
    match item {
        x if x == items::COAL => 1600,
        // Fase 11 (wiki Lava: "Lava can be used to make obsidian ... or
        // used in a furnace in a bucket ... burning time is 1000 seconds"
        // = 20000 ticks = 100 ítems).
        x if x == items::LAVA_BUCKET => 20000,
        x if x == blocks::OAK_PLANKS as u16 => 300,
        // Fase 21B (wiki Trapdoor_2011 Trivia: «Trapdoors can be used
        // as fuel in a furnace but burn only as much as a wooden
        // plank» — FIEL: 300 ticks, lo que arde el tablón del clon).
        // El portón NO entra (wiki calla → sin combustible, 0).
        x if x == items::TRAPDOOR => 300,
        // Fase 20 (wiki Fence_2011: «Fences can also be used to fuel
        // a furnace, although the player would be better off using
        // the one and a half wooden planks used to create each fence»
        // — la wiki no da cifra → VALOR RELLENO: 3 palos × 100 = lo
        // que arden los tablones (misma madera)).
        x if x == items::FENCE => 300,
        // Fase 15A: la Bookshelf arde como los tablones (misma receta
        // de madera; decisión documentada en ROADMAP 15A — la wiki
        // Fuel 2011 no la lista).
        x if x == blocks::BOOKSHELF as u16 => 300,
        // Fase 17B (wiki Jukebox_2011: «can be used as a Furnace fuel,
        // but this is inefficient as it wastes a diamond»): la wiki no
        // da valor de combustión → relleno documentado BAJO (100 ticks,
        // comparable a una rama) reflejando lo «inefficiente» que es
        // quemar un jukebox (desperdicia un diamante).
        x if x == blocks::JUKEBOX as u16 => 100,
        x if x == items::STICK => 100,
        _ => 0,
    }
}

/// ¿El ítem es combustible (arde en el horno)?
#[inline]
pub fn is_fuel(item: u16) -> bool {
    fuel_ticks(item) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ore() -> Slot {
        Slot {
            item: blocks::IRON_ORE as u16,
            count: 1,
            dur: 0,
            ench: 0,
        }
    }
    fn coal(n: u8) -> Slot {
        Slot {
            item: items::COAL,
            count: n,
            dur: 0,
            ench: 0,
        }
    }

    /// Horno con mineral de hierro en la entrada y carbón en el
    /// combustible (listo para fundir).
    fn lit_oven(coals: u8) -> FurnaceState {
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = ore();
        f.slots[SLOT_FUEL] = coal(coals);
        f
    }

    #[test]
    fn smelt_recipes_match_wiki_1_0() {
        assert_eq!(
            smelt_result(blocks::IRON_ORE as u16),
            Some(items::IRON_INGOT)
        );
        assert_eq!(smelt_result(blocks::SAND as u16), Some(blocks::GLASS as u16));
        assert_eq!(
            smelt_result(blocks::COBBLESTONE as u16),
            Some(blocks::STONE as u16)
        );
        // Mineral de oro (Fase 12B; wiki Gold Ore §Smelting).
        assert_eq!(
            smelt_result(blocks::GOLD_ORE as u16),
            Some(items::GOLD_INGOT)
        );
        // Ítems sin receta de fundición.
        assert_eq!(smelt_result(blocks::DIRT as u16), None);
        assert_eq!(smelt_result(items::COAL), None);
        assert_eq!(smelt_result(items::STONE_PICKAXE), None);
        assert_eq!(smelt_result(0), None);
    }

    #[test]
    fn smelt_recipes_redstone_ore_fase12() {
        // Fase 12 (wiki Redstone Dust §Smelting): el mineral de redstone
        // se funde en 1 polvo de redstone.
        assert_eq!(
            smelt_result(blocks::REDSTONE_ORE as u16),
            Some(items::REDSTONE)
        );
        // El mineral BRILLANTE (transitorio) no se funde: nunca se
        // consigue como ítem.
        assert_eq!(smelt_result(blocks::GLOWING_REDSTONE_ORE as u16), None);
        // Y el polvo NO se vuelve a fundir.
        assert_eq!(smelt_result(items::REDSTONE), None);
    }

    #[test]
    fn smelt_recipes_cook_meats_fase9() {
        // Fase 9 (wiki Smelting): la carne cruda se cocina en el horno.
        assert_eq!(
            smelt_result(items::RAW_PORKCHOP),
            Some(items::COOKED_PORKCHOP)
        );
        assert_eq!(smelt_result(items::RAW_BEEF), Some(items::STEAK));
        assert_eq!(smelt_result(items::RAW_CHICKEN), Some(items::COOKED_CHICKEN));
        // La carne YA cocinada no se vuelve a fundir.
        assert_eq!(smelt_result(items::COOKED_PORKCHOP), None);
        assert_eq!(smelt_result(items::STEAK), None);
        assert_eq!(smelt_result(items::COOKED_CHICKEN), None);
        // Y la cocción completa funciona como el resto (200 ticks).
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = Slot {
            item: items::RAW_PORKCHOP,
            count: 1,
            dur: 0,
            ench: 0,
        };
        f.slots[SLOT_FUEL] = coal(1);
        for _ in 0..SMELT_TICKS {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT].item, items::COOKED_PORKCHOP);
        assert_eq!(f.slots[SLOT_OUTPUT].count, 1);
    }

    // --- Fase 18C (ROADMAP 18C §2; wiki Cooked_Fish_2011/Raw_Fish_2011) ---

    #[test]
    fn fase18c_smelt_raw_fish() {
        // «obtained when raw fish is cooked in a furnace» (wiki
        // Cooked_Fish_2011); Raw_Fish_2011: cookable=Yes.
        assert_eq!(smelt_result(items::RAW_FISH), Some(items::COOKED_FISH));
        // El pescado YA cocido no se vuelve a fundir (cookable=No).
        assert_eq!(smelt_result(items::COOKED_FISH), None);
        // Y la cocción completa funciona como el resto (200 ticks).
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = Slot {
            item: items::RAW_FISH,
            count: 1,
            dur: 0,
            ench: 0,
        };
        f.slots[SLOT_FUEL] = coal(1);
        for _ in 0..SMELT_TICKS {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT].item, items::COOKED_FISH);
        assert_eq!(f.slots[SLOT_OUTPUT].count, 1);
    }

    // --- Fase 22A (ROADMAP 22A §2; wiki Cactus_2011) ---------------

    #[test]
    fn fase22a_smelt_cactus() {
        // «Cactus can be cooked in a furnace to make cactus green
        // dye» (wiki Cactus_2011). El ítem del cactus es 303 (el
        // bloque 166 ≥ 143 necesita forma de ítem).
        assert_eq!(smelt_result(items::CACTUS), Some(items::CACTUS_GREEN));
        // El tinte verde NO se vuelve a fundir.
        assert_eq!(smelt_result(items::CACTUS_GREEN), None);
        // La cocción completa funciona como el resto (200 ticks).
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = Slot {
            item: items::CACTUS,
            count: 1,
            dur: 0,
            ench: 0,
        };
        f.slots[SLOT_FUEL] = coal(1);
        for _ in 0..SMELT_TICKS {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT].item, items::CACTUS_GREEN);
        assert_eq!(f.slots[SLOT_OUTPUT].count, 1);
    }

    #[test]
    fn fuel_values_match_wiki() {
        // wiki Fuel: carbón 8 ítems (1600 t), tablones 1.5 (300 t),
        // palo 0.5 (100 t).
        assert_eq!(fuel_ticks(items::COAL), 1600);
        assert_eq!(fuel_ticks(blocks::OAK_PLANKS as u16), 300);
        assert_eq!(fuel_ticks(items::STICK), 100);
        // Fase 15A: la estantería arde como los tablones.
        assert_eq!(fuel_ticks(blocks::BOOKSHELF as u16), 300);
        // Fase 20 (wiki Fence_2011: «Fences can also be used to fuel
        // a furnace» — sin cifra → relleno 300 = 3 palos × 100, lo
        // que arden los tablones; ROADMAP 20 §2). Barras/panel NO
        // arden.
        assert_eq!(fuel_ticks(items::FENCE), 300);
        assert_eq!(fuel_ticks(items::IRON_BARS), 0);
        assert_eq!(fuel_ticks(items::GLASS_PANE), 0);
        assert_eq!(fuel_ticks(blocks::DIRT as u16), 0);
        assert!(is_fuel(items::COAL) && !is_fuel(blocks::DIRT as u16));
    }

    #[test]
    fn smelts_one_item_in_200_ticks_and_consumes_fuel_immediately() {
        let mut f = lit_oven(1);
        // El combustible se consume AL EMPEZAR (wiki: "consumed
        // immediately"), no al terminar el ítem.
        f.tick();
        assert_eq!(f.slots[SLOT_FUEL], Slot::EMPTY, "el carbón se consume al empezar");
        assert_eq!(f.burn, 1599, "el tick de arranque ya consume 1 tick de llama");
        assert_eq!(f.burn_max, 1600);
        assert_eq!(f.cook, 1, "el tick de arranque ya cuenta como progreso");
        // 200 ticks -> 1 lingote.
        for _ in 1..SMELT_TICKS {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT], Slot { item: items::IRON_INGOT, count: 1, dur: 0, ench: 0 });
        assert_eq!(f.slots[SLOT_INPUT], Slot::EMPTY);
        assert_eq!(f.cook, 0);
        // La llama se consumió 1 tick por cada uno de los 200 del ítem.
        assert_eq!(f.burn, 1400);
    }

    #[test]
    fn one_coal_smelts_eight_items_and_keeps_burning() {
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = Slot { item: blocks::IRON_ORE as u16, count: 8, dur: 0, ench: 0 };
        f.slots[SLOT_FUEL] = coal(1);
        // 8 ítems × 200 ticks = 1600 = la quemadura completa del carbón.
        for _ in 0..1600 {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT].count, 8);
        assert_eq!(f.slots[SLOT_INPUT], Slot::EMPTY);
        assert_eq!(f.burn, 0, "el carbón se agota justo al terminar el 8º ítem");
        // wiki: sin combustible ya no se consume nada más.
        f.tick();
        assert_eq!(f.burn, 0);
    }

    #[test]
    fn fuel_keeps_burning_with_empty_input() {
        // wiki: el carbón quema sus 80 s completas aunque solo se procesa
        // 1 ítem ("wasting seven items' worth of processing").
        let mut f = lit_oven(1);
        for _ in 0..SMELT_TICKS {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT].count, 1);
        assert_eq!(f.burn, 1400, "la llama sigue con 1400 ticks por quemar");
        // La entrada se vacía: la llama continúa pero no hay progreso.
        let burn_before = f.burn;
        for _ in 0..100 {
            f.tick();
        }
        assert_eq!(f.burn, burn_before - 100);
        assert_eq!(f.slots[SLOT_OUTPUT].count, 1);
    }

    #[test]
    fn next_fuel_unit_is_taken_immediately_when_possible() {
        // wiki: "When a fuel item is fully consumed and the input slot is
        // not empty, another one is taken from the fuel slot, and the
        // gauge resets."
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = Slot { item: blocks::IRON_ORE as u16, count: 9, dur: 0, ench: 0 };
        f.slots[SLOT_FUEL] = coal(2);
        // 8 ítems gastan EXACTAMENTE los 1600 ticks del 1º carbón.
        for _ in 0..1600 {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT].count, 8);
        // En el tick 1600 la llama se agotó y la entrada NO está vacía:
        // el 2º carbón se consume al instante y la medida se reinicia
        // (era el último -> la ranura queda vacía).
        assert_eq!(f.slots[SLOT_FUEL], Slot::EMPTY, "el 2º carbón se consumió");
        assert_eq!(f.burn, 1599, "medida reiniciada con el carbón nuevo");
        assert_eq!(f.burn_max, 1600);
        assert_eq!(f.cook, 0, "el 8º ítem terminó justo en ese tick");
        // El 9º ítem empieza en el tick siguiente.
        f.tick();
        assert_eq!(f.cook, 1);
        assert_eq!(f.burn, 1598);
    }

    #[test]
    fn fuel_exhausted_mid_item_resets_progress_in_1_0() {
        // 1.0 (pre-14w02a): el combustible se agota a mitad de ítem y el
        // progreso se REINICIA (el retroceso a doble velocidad es de 1.8).
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = ore();
        f.slots[SLOT_FUEL] = Slot { item: items::STICK, count: 1, dur: 0, ench: 0 }; // 100 t
        for _ in 0..150 {
            f.tick();
        }
        // El palo (100 t) se agotó en el tick 100 con cook=100 -> reinicia.
        assert_eq!(f.slots[SLOT_OUTPUT], Slot::EMPTY);
        assert_eq!(f.slots[SLOT_FUEL], Slot::EMPTY);
        assert_eq!(f.cook, 0, "1.0 reinicia el progreso al agotarse el combustible");
        assert_eq!(f.burn, 0);
    }

    #[test]
    fn full_output_pauses_smelting_but_fuel_keeps_burning() {
        // wiki Smelting: salida llena -> el procesado se pausa (sin
        // consumo de progreso) pero la llama sigue; al agotarse no se
        // consume combustible nuevo hasta despejar la salida.
        let mut f = lit_oven(1);
        for _ in 0..100 {
            f.tick();
        }
        assert_eq!(f.cook, 100);
        // La salida se llena a mitad de ítem: el progreso se CONSERVA
        // (pausa), no se reinicia.
        f.slots[SLOT_OUTPUT] = Slot { item: items::IRON_INGOT, count: 64, dur: 0, ench: 0 };
        for _ in 0..200 {
            f.tick();
        }
        assert_eq!(f.cook, 100, "el progreso se pausa, no se reinicia");
        assert_eq!(f.burn, 1300, "la llama sigue quemándose (1600-300)");
        // Se despeja la salida: con llama restante, el progreso continúa.
        f.slots[SLOT_OUTPUT] = Slot::EMPTY;
        f.tick();
        assert_eq!(f.cook, 101);
    }

    #[test]
    fn full_output_from_start_does_not_consume_fuel() {
        // Minecraft solo consume combustible cuando hay algo que fundir
        // de verdad: con la salida llena desde el inicio, la llama no
        // llega a encenderse y el combustible se conserva.
        let mut f = lit_oven(1);
        f.slots[SLOT_OUTPUT] = Slot { item: items::IRON_INGOT, count: 64, dur: 0, ench: 0 };
        for _ in 0..300 {
            f.tick();
        }
        assert_eq!(f.burn, 0, "sin llama: la fundición no puede empezar");
        assert_eq!(f.slots[SLOT_FUEL], coal(1), "el carbón se conserva");
        assert_eq!(f.cook, 0);
    }

    #[test]
    fn changing_input_item_resets_progress() {
        let mut f = lit_oven(1);
        for _ in 0..100 {
            f.tick();
        }
        assert_eq!(f.cook, 100);
        // Se sustituye la entrada por arena (otra receta): progreso a cero.
        f.slots[SLOT_INPUT] = Slot { item: blocks::SAND as u16, count: 1, dur: 0, ench: 0 };
        f.tick();
        assert_eq!(f.cook, 1, "el progreso reinicia y empieza a cuenta la arena");
        assert_eq!(f.cook_item, blocks::SAND as u16);
    }

    #[test]
    fn empty_furnace_does_nothing() {
        let mut f = FurnaceState::new();
        for _ in 0..500 {
            f.tick();
        }
        assert_eq!(f, FurnaceState::new());
    }

    #[test]
    fn coal_smelts_a_full_stack_of_sand_into_glass() {
        // Economía de fundición: 1 carbón (8 ítems) funde 8 arena -> 8
        // vidrio (receta wiki: Sand -> Glass).
        let mut f = FurnaceState::new();
        f.slots[SLOT_INPUT] = Slot { item: blocks::SAND as u16, count: 8, dur: 0, ench: 0 };
        f.slots[SLOT_FUEL] = coal(1);
        for _ in 0..1600 {
            f.tick();
        }
        assert_eq!(f.slots[SLOT_OUTPUT], Slot { item: blocks::GLASS as u16, count: 8, dur: 0, ench: 0 });
    }

    #[test]
    fn fase23_arcilla_se_funde_en_ladrillo() {
        assert_eq!(smelt_result(items::CLAY_BALL), Some(items::BRICK));
        // La bola de arcilla no es combustible.
        assert_eq!(fuel_ticks(items::CLAY_BALL), 0);
    }

}
