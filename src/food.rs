//! Fase 9 del roadmap — Comida y hambre (wiki [Food] / [Hunger] /
//! [Exhaustion]).
//!
//! Modelo fiel a Java 1.0 (Beta 1.9 → 1.0.0), con los valores de la wiki:
//!
//! - **Hambre**: 20 puntos = 10 muslos (wiki Hunger). Se representa en el
//!   HUD a la derecha de la hotbar, opuesta a la barra de vida.
//! - **Saturación** (oculta): valor auxiliar que se consume ANTES que el
//!   hambre (wiki Food § Saturation). No puede exceder el hambre actual.
//!   Un mundo nuevo empieza con 5.0 de saturación.
//! - **Agotamiento** (wiki Exhaustion): las acciones.energy-intitivas
//!   acumulan agotamiento; cada 4.0 se restablece a 0.0 y consume 1 punto
//!   (primero saturación, después hambre). Valores de la época 1.0
//!   (anteriores a la rebaja de 1.11/16w32a, verificada en el historial
//!   de la wiki): sprint 0.1/m, salto 0.2, salto esprintando 0.8, romper
//!   un bloque 0.025, recibir daño 0.3. (Nadar 0.015/m y atacar 0.1 no
//!   aplican todavía: el agua llega en la Fase 11 y los mobs en la 10.)
//! - **Regeneración natural** (wiki Hunger § Natural regeneration; Beta
//!   1.9: "the player can regenerate if the hunger meter is 90% or
//!   over"): con hambre ≥ 18/20 se cura 1 HP cada 4 s (80 ticks). En 1.0
//!   la regeneración NO acumula agotamiento (eso llegó en 1.6.1/13w23a).
//! - **Hambruna** (wiki Hunger § Starvation): con hambre 0 se pierde 1 HP
//!   cada 4 s. Dificultad Normal (la única de este clon): el daño se
//!   detiene con 1 HP o menos — la hambruna NO mata en Normal.
//! - **Esprint**: requiere hambre ≥ 7 (wiki Hunger § Sprinting: por
//!   debajo de 7 no se puede esprintar hasta recuperar 7).
//! - **Comer** (wiki Food § Eating): clic derecho con la comida en la
//!   mano. En supervivencia NO se puede comer con el hambre llena (20/20;
//!   wiki "Eating while at full hunger"); en creativo cualquier comida a
//!   cualquier hora. Valores de comida/saturación de la wiki (estables
//!   desde Beta 1.9 para estos ítems): manzana 4/2.4, pan 5/6.0,
//!   chuleta cruda/cocinada 3/1.8 → 8/12.8, ternera cruda/steak 3/1.8 →
//!   8/12.8, pollo crudo/cocinado 2/1.2 → 6/7.2, carne podrida 4/0.8.
//!   Los efectos negativos de la comida cruda (Hunger effect) son
//!   posteriores a 1.0 y no se implementan.
//! - **Modo creativo**: el hambre no se consume ni daña (wiki Game mode);
//!   la barra no se muestra en el HUD.

use crate::items;

/// Hambre máxima: 20 puntos = 10 muslos (wiki Hunger).
pub const MAX_FOOD: i32 = 20;

/// Saturación con la que empieza un mundo nuevo (wiki Food § Saturation).
pub const START_SATURATION: f32 = 5.0;

// --- Agotamiento por acción (wiki Exhaustion § Energy-intensive
// actions; valores de la época 1.0, previos a 1.11/16w32a) ---

/// Esprintar: 0.1 de agotamiento por metro recorrido.
pub const EXH_SPRINT_PER_M: f32 = 0.1;
/// Saltar: 0.2 por salto en 1.0 (la 1.11 lo rebajó a 0.05).
pub const EXH_JUMP: f32 = 0.2;
/// Saltar esprintando: 0.8 por salto en 1.0 (historial wiki: 0.8 en Beta
/// 1.9 → 0.2 en 1.3.1/12w18a → 0.8 en 1.7.2/13w36a → 0.2 en 1.11).
pub const EXH_SPRINT_JUMP: f32 = 0.8;
/// Romper un bloque: 0.025 por bloque en 1.0 (la 1.11 lo rebajó a 0.005).
pub const EXH_BREAK_BLOCK: f32 = 0.025;
/// Recibir daño: 0.3 por instancia en 1.0 (la 1.11 lo rebajó a 0.1).
pub const EXH_DAMAGE: f32 = 0.3;
/// Umbral de agotamiento: al reaches 4.0 se consume 1 punto (wiki).
pub const EXH_PER_POINT: f32 = 4.0;

// --- Regeneración y hambruna (wiki Hunger) ---

/// Intervalo de regeneración natural: 4 s = 80 ticks (wiki: "every 4
/// seconds (80 ticks)"; el ritmo de 80 ticks es el anterior a la 1.11).
pub const REGEN_INTERVAL_MS: f32 = 4000.0;
/// Hambre mínima para regenerarse: 18/20 = 90% (Beta 1.9 + wiki).
pub const REGEN_FOOD_MIN: i32 = 18;
/// Intervalo de daño por hambruna: 4 s = 80 ticks (wiki Starvation).
pub const STARVE_INTERVAL_MS: f32 = 4000.0;
/// En Normal el daño por hambruna se detiene con 1 HP o menos (wiki:
/// "On Normal difficulty, starvation damage stops when the player's
/// health is at 1 HP or below"). La hambruna NO mata en Normal.
pub const STARVE_MIN_HEALTH: i32 = 1;
/// Hambre mínima para poder esprintar: 7 (wiki Hunger § Sprinting).
pub const SPRINT_FOOD_MIN: i32 = 7;

/// Valores de comida de un ítem (wiki Food: tablas "Food hunger values"
/// y "Food saturation values").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodValues {
    /// Puntos de hambre que restaura.
    pub hunger: i32,
    /// Puntos de saturación que restaura.
    pub saturation: f32,
}

/// Valores de comida de un ítem (None si no es comida; wiki Food).
pub fn values(id: u16) -> Option<FoodValues> {
    match id {
        x if x == items::APPLE => Some(FoodValues { hunger: 4, saturation: 2.4 }),
        x if x == items::BREAD => Some(FoodValues { hunger: 5, saturation: 6.0 }),
        x if x == items::RAW_PORKCHOP => Some(FoodValues { hunger: 3, saturation: 1.8 }),
        x if x == items::COOKED_PORKCHOP => Some(FoodValues { hunger: 8, saturation: 12.8 }),
        x if x == items::RAW_BEEF => Some(FoodValues { hunger: 3, saturation: 1.8 }),
        x if x == items::STEAK => Some(FoodValues { hunger: 8, saturation: 12.8 }),
        x if x == items::RAW_CHICKEN => Some(FoodValues { hunger: 2, saturation: 1.2 }),
        x if x == items::COOKED_CHICKEN => Some(FoodValues { hunger: 6, saturation: 7.2 }),
        // --- Fase 18C ---
        // Pescado crudo (wiki Raw_Fish_2011 rev 205028: «restores
        // {{Hungerbar|2}}»; tabla Food_2011: saturación 1.2).
        x if x == items::RAW_FISH => Some(FoodValues { hunger: 2, saturation: 1.2 }),
        // Pescado cocido (wiki Cooked_Fish_2011 rev 204646: «restores
        // {{Hungerbar|5}} ... Bread heals for the same as Cooked
        // Fish»; tabla Food_2011: saturación 6.0).
        x if x == items::COOKED_FISH => Some(FoodValues { hunger: 5, saturation: 6.0 }),
        x if x == items::ROTTEN_FLESH => Some(FoodValues { hunger: 4, saturation: 0.8 }),
        // --- Fase 16C ---
        // Rodaja de melón (wiki Melon_Slice_2011 rev 204360: "Each
        // melon slice restores {{hungerbar|2}} and 1.2 points of
        // Food Saturation";Food_2011 rev 207213 coincide).
        x if x == items::MELON_SLICE => Some(FoodValues { hunger: 2, saturation: 1.2 }),
        // Estofado de champiñones (wiki Mushroom_Stew_2011 rev
        // 204916: "restores the same amount of food points as Steak
        // and Cooked Porkchops" = 8; Food_2011: saturación 9.6). Al
        // comerse DEVUELVE el bowl (lo hace `try_eat` en main.rs —
        // food.rs es puro).
        x if x == items::MUSHROOM_STEW => Some(FoodValues { hunger: 8, saturation: 9.6 }),
        // Fase 23 (wiki Cookie_2011 + Food_2011): 1 punto de hambre y
        // 0.2 de saturación por galleta.
        x if x == items::COOKIE => Some(FoodValues { hunger: 1, saturation: 0.2 }),
        _ => None,
    }
}

/// ¿Este ítem es comida? (wiki Food).
#[inline]
pub fn is_food(id: u16) -> bool {
    values(id).is_some()
}

/// Eventos de un tick de hambre (lo aplica el llamador: `food.rs` es puro
/// y no depende del jugador ni del GL).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FoodEvents {
    /// HP regenerados este tick (hambre ≥ 18, cada 4 s).
    pub healed: i32,
    /// Daños por hambruna este tick (hambre 0, cada 4 s). El llamador los
    /// aplica con el tope de Normal (se detienen a 1 HP).
    pub starved: i32,
}

/// Estado de comida del jugador (Fase 9; wiki Food/Hunger).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoodState {
    /// Hambre actual (0..=20).
    pub food: i32,
    /// Saturación oculta (0..=food; wiki Food § Saturation).
    pub saturation: f32,
    /// Agotamiento acumulado [0, 4.0) (wiki Exhaustion).
    pub exhaustion: f32,
    /// Acumulador de ms para la regeneración (solo avanza con hambre ≥ 18).
    regen_ms: f32,
    /// Acumulador de ms para la hambruna (solo avanza con hambre 0).
    starve_ms: f32,
}

impl FoodState {
    /// Estado de un mundo nuevo: hambre llena y 5.0 de saturación.
    pub fn new() -> Self {
        FoodState {
            food: MAX_FOOD,
            saturation: START_SATURATION,
            exhaustion: 0.0,
            regen_ms: 0.0,
            starve_ms: 0.0,
        }
    }

    /// ¿Se puede esprintar? (wiki Hunger § Sprinting: el esprint se
    /// pierde con hambre ≤ 6 y se recupera con ≥ 7).
    #[inline]
    pub fn can_sprint(&self) -> bool {
        self.food >= SPRINT_FOOD_MIN
    }

    /// ¿Se puede comer este ítem ahora? (wiki Food § Eating while at full
    /// hunger: en supervivencia no se come con el hambre llena; en
    /// creativo, cualquier comida a cualquier hora).
    pub fn can_eat(&self, id: u16, creative: bool) -> bool {
        is_food(id) && (creative || self.food < MAX_FOOD)
    }

    /// Aplica los valores de comida de `id` (wiki Food): el hambre sube
    /// hasta 20 y la saturación hasta el hambre resultante ("the
    /// saturation amount cannot exceed their hunger amount"). Devuelve
    /// false si el ítem no es comida o no se puede comer ahora. El
    /// llamador consume el ítem del inventario si devuelve true.
    pub fn eat(&mut self, id: u16, creative: bool) -> bool {
        if !self.can_eat(id, creative) {
            return false;
        }
        let v = values(id).unwrap();
        self.food = (self.food + v.hunger).min(MAX_FOOD);
        self.saturation = (self.saturation + v.saturation).min(self.food as f32);
        true
    }

    /// Fase 18B (ROADMAP 18B §5; wiki Cake_2011 + Food_2011): comer UNA
    /// porción de un pastel COLOCADO. El pastel NO es comida normal
    /// (`values` no lo incluye — no se come en la mano, wiki: «cake must
    /// be placed like other blocks on a surface before being eaten»), así
    /// que los números de la tabla Food_2011 se aplican directa: por
    /// porción hambre +2 y saturación +0.4 (6 porciones = {{hungerbar|12}}
    /// de hambre y 2.4 de saturación en total).
    ///
    /// El gate de «poder comer» replica la regla CONGELADA de
    /// [`can_eat`]: en supervivencia exige hambre < 20; en creativo se
    /// come siempre. La trivia de la wiki («al menos media barra de
    /// hambre») NO se implementa — desviación documentada (coherente
    /// con 9/16C). Devuelve false si no se puede comer ahora.
    pub fn eat_cake_slice(&mut self, creative: bool) -> bool {
        if !(creative || self.food < MAX_FOOD) {
            return false;
        }
        self.food = (self.food + 2).min(MAX_FOOD);
        self.saturation = (self.saturation + 0.4).min(self.food as f32);
        true
    }

    /// Acumula agotamiento (wiki Exhaustion): cada 4.0 se restablece a
    /// 0.0 y consume 1 punto — primero saturación, después hambre.
    pub fn add_exhaustion(&mut self, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        self.exhaustion += amount;
        while self.exhaustion >= EXH_PER_POINT {
            self.exhaustion -= EXH_PER_POINT;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else {
                self.food = (self.food - 1).max(0);
            }
        }
        // Guardas contra deriva de f32: el residuo nunca llega a 4.0.
        self.exhaustion = self.exhaustion.clamp(0.0, EXH_PER_POINT - 1e-4);
    }

    /// Ticks de regeneración/hambruna. `active` = el mundo está activo y
    /// el jugador vivo en supervivencia (en pausa/creativo/muerto los
    /// temporizadores se congelan; wiki: el hambre no se consume en
    /// creativo). Devuelve los eventos que el llamador aplica al jugador.
    pub fn tick(&mut self, dt_ms: f32, active: bool) -> FoodEvents {
        let mut ev = FoodEvents::default();
        if !active || dt_ms <= 0.0 {
            return ev;
        }
        // Regeneración natural: hambre ≥ 18 → 1 HP cada 4 s (wiki).
        if self.food >= REGEN_FOOD_MIN {
            self.regen_ms += dt_ms;
            while self.regen_ms >= REGEN_INTERVAL_MS {
                self.regen_ms -= REGEN_INTERVAL_MS;
                ev.healed += 1;
            }
        } else {
            self.regen_ms = 0.0;
        }
        // Hambruna: hambre 0 → 1 daño cada 4 s (wiki Starvation).
        if self.food == 0 {
            self.starve_ms += dt_ms;
            while self.starve_ms >= STARVE_INTERVAL_MS {
                self.starve_ms -= STARVE_INTERVAL_MS;
                ev.starved += 1;
            }
        } else {
            self.starve_ms = 0.0;
        }
        ev
    }

    /// Fija el hambre (comandos de IA/autotest) y opcionalmente la
    /// saturación; el agotamiento se reinicia para que las pruebas sean
    /// deterministas.
    pub fn set(&mut self, food: i32, saturation: Option<f32>) {
        self.food = food.clamp(0, MAX_FOOD);
        if let Some(s) = saturation {
            self.saturation = s.clamp(0.0, self.food as f32);
        }
        self.exhaustion = 0.0;
        self.regen_ms = 0.0;
        self.starve_ms = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_world_defaults_match_wiki() {
        let f = FoodState::new();
        assert_eq!(f.food, MAX_FOOD);
        assert_eq!(f.saturation, START_SATURATION);
        assert_eq!(f.exhaustion, 0.0);
        assert!(f.can_sprint());
    }

    #[test]
    fn food_values_match_wiki_tables() {
        // Wiki Food: "Food hunger values" + "Food saturation values"
        // (estables desde Beta 1.9 para estos ítems).
        let cases: [(u16, i32, f32); 9] = [
            (items::APPLE, 4, 2.4),
            (items::BREAD, 5, 6.0),
            (items::RAW_PORKCHOP, 3, 1.8),
            (items::COOKED_PORKCHOP, 8, 12.8),
            (items::RAW_BEEF, 3, 1.8),
            (items::STEAK, 8, 12.8),
            (items::RAW_CHICKEN, 2, 1.2),
            (items::COOKED_CHICKEN, 6, 7.2),
            (items::ROTTEN_FLESH, 4, 0.8),
        ];
        for (id, hunger, sat) in cases {
            let v = values(id).unwrap_or_else(|| panic!("{} debe ser comida", id));
            assert_eq!(v.hunger, hunger, "hambre de {}", id);
            assert!((v.saturation - sat).abs() < 1e-6, "saturación de {}", id);
        }
        // Lo que no es comida.
        assert!(values(items::COAL).is_none());
        assert!(values(items::STONE_PICKAXE).is_none());
        assert!(values(crate::blocks::DIRT as u16).is_none());
        assert!(!is_food(items::COAL));
    }

    #[test]
    fn eat_restores_hunger_and_saturation() {
        let mut f = FoodState::new();
        f.set(10, Some(0.0));
        assert!(f.eat(items::APPLE, false));
        assert_eq!(f.food, 14); // 10 + 4 (wiki Apple)
        assert!((f.saturation - 2.4).abs() < 1e-6); // wiki: saturación 2.4
        // Pan sobre hambre 17: 17 + 5 → tope 20; saturación ≤ hambre.
        f.set(17, Some(0.0));
        assert!(f.eat(items::BREAD, false));
        assert_eq!(f.food, MAX_FOOD);
        assert!(f.saturation <= f.food as f32);
    }

    #[test]
    fn saturation_never_exceeds_food() {
        let mut f = FoodState::new();
        f.set(10, Some(9.0));
        // Carne podrida (4/0.8): hambre 14, saturación min(9.8, 14) = 9.8.
        assert!(f.eat(items::ROTTEN_FLESH, false));
        assert_eq!(f.food, 14);
        assert!((f.saturation - 9.8).abs() < 1e-6);
        // Con hambre baja la saturación queda capped al hambre.
        let mut g = FoodState::new();
        g.set(5, Some(4.0));
        assert!(g.eat(items::APPLE, false)); // hambre 9, sat 4+2.4=6.4 > 9? no
        assert!(g.saturation <= g.food as f32);
    }

    #[test]
    fn cannot_eat_at_full_hunger_in_survival() {
        let mut f = FoodState::new();
        // Wiki "Eating while at full hunger": supervivencia no come con
        // hambre 20/20.
        assert!(!f.can_eat(items::BREAD, false));
        assert!(!f.eat(items::BREAD, false));
        assert_eq!(f.food, MAX_FOOD);
        // Creativo: cualquier comida a cualquier hora.
        assert!(f.can_eat(items::BREAD, true));
        assert!(f.eat(items::BREAD, true));
    }

    #[test]
    fn non_food_is_rejected() {
        let mut f = FoodState::new();
        f.set(10, None);
        assert!(!f.eat(items::COAL, false));
        assert!(!f.eat(items::STONE_PICKAXE, false));
        assert_eq!(f.food, 10);
    }

    #[test]
    fn exhaustion_consumes_saturation_first() {
        let mut f = FoodState::new();
        f.set(10, Some(5.0));
        // Wiki Exhaustion: 4.0 de agotamiento = 1 punto, primero
        // saturación.
        f.add_exhaustion(4.0);
        assert_eq!(f.food, 10, "la saturación absorbe el agotamiento");
        assert!((f.saturation - 4.0).abs() < 1e-6);
        // Agotar la saturación (5 puntos = 20.0 de agotamiento).
        f.add_exhaustion(16.0);
        assert_eq!(f.saturation, 0.0);
        assert_eq!(f.food, 10);
        // El siguiente punto ya come hambre.
        f.add_exhaustion(4.0);
        assert_eq!(f.food, 9);
        assert!((f.exhaustion).abs() < 1e-6);
    }

    #[test]
    fn exhaustion_threshold_and_remainder() {
        let mut f = FoodState::new();
        f.set(20, Some(0.0));
        f.add_exhaustion(3.99);
        assert_eq!(f.food, 20, "3.99 < 4.0 no consume nada");
        f.add_exhaustion(0.01); // total 4.00
        assert_eq!(f.food, 19);
        assert!(f.exhaustion < 1e-3);
        // 8.5 → 2 puntos + residuo 0.5.
        f.add_exhaustion(8.5);
        assert_eq!(f.food, 17);
        assert!((f.exhaustion - 0.5).abs() < 1e-3);
        // El hambre nunca baja de 0.
        f.set(0, Some(0.0));
        f.add_exhaustion(100.0);
        assert_eq!(f.food, 0);
    }

    #[test]
    fn exhaustion_rates_are_the_1_0_values() {
        // Wiki Exhaustion (historial 1.11/16w32a): los valores de la
        // época 1.0 eran mayores que los actuales.
        assert_eq!(EXH_SPRINT_PER_M, 0.1);
        assert_eq!(EXH_JUMP, 0.2); // 1.11: 0.05
        assert_eq!(EXH_SPRINT_JUMP, 0.8); // 1.3.1: 0.2; 1.11: 0.2
        assert_eq!(EXH_BREAK_BLOCK, 0.025); // 1.11: 0.005
        assert_eq!(EXH_DAMAGE, 0.3); // 1.11: 0.1
        assert_eq!(EXH_PER_POINT, 4.0);
        // 20 saltos = 4.0 → 1 punto de hambre.
        let mut f = FoodState::new();
        f.set(20, Some(0.0));
        for _ in 0..20 {
            f.add_exhaustion(EXH_JUMP);
        }
        assert_eq!(f.food, 19);
        // 5 saltos esprintando = 4.0 → 1 punto.
        let mut g = FoodState::new();
        g.set(20, Some(0.0));
        for _ in 0..5 {
            g.add_exhaustion(EXH_SPRINT_JUMP);
        }
        assert_eq!(g.food, 19);
    }

    #[test]
    fn regen_at_food_18_every_80_ticks() {
        // Wiki Hunger § Natural regeneration: hambre ≥ 18 → 1 HP cada
        // 4 s (80 ticks). Beta 1.9: "regenerate if the hunger meter is
        // 90% or over" (18/20).
        let mut f = FoodState::new();
        f.set(18, None);
        assert_eq!(f.tick(3900.0, true), FoodEvents::default());
        let ev = f.tick(200.0, true); // 4100 ms en total
        assert_eq!(ev.healed, 1);
        assert!(f.regen_ms < REGEN_INTERVAL_MS);
        // Con hambre 17 NO regenera y el temporizador se reinicia.
        f.set(17, None);
        assert_eq!(f.tick(3900.0, true), FoodEvents::default());
        assert_eq!(f.tick(3900.0, true), FoodEvents::default());
        assert_eq!(f.regen_ms, 0.0);
        // En pausa/creativo/muerto (active=false) se congela.
        f.set(20, None);
        assert_eq!(f.tick(10_000.0, false), FoodEvents::default());
        assert_eq!(f.regen_ms, 0.0);
        // 2 intervalos de 4 s = 2 HP.
        let ev2 = f.tick(8100.0, true);
        assert_eq!(ev2.healed, 2);
    }

    #[test]
    fn starvation_at_food_zero_every_80_ticks() {
        // Wiki Hunger § Starvation: hambre 0 → 1 daño cada 4 s.
        let mut f = FoodState::new();
        f.set(0, None);
        assert_eq!(f.tick(3900.0, true), FoodEvents::default());
        let ev = f.tick(200.0, true);
        assert_eq!(ev.starved, 1);
        // Con hambre > 0 no hay hambruna y el temporizador se reinicia.
        f.set(1, None);
        assert_eq!(f.tick(10_000.0, true), FoodEvents::default());
        assert_eq!(f.starve_ms, 0.0);
    }

    #[test]
    fn sprint_requires_food_above_6() {
        // Wiki Hunger § Sprinting: se pierde con hambre ≤ 6, se recupera
        // con ≥ 7.
        let mut f = FoodState::new();
        f.set(7, None);
        assert!(f.can_sprint());
        f.set(6, None);
        assert!(!f.can_sprint());
        f.set(20, None);
        assert!(f.can_sprint());
    }

    #[test]
    fn set_clamps_and_resets() {
        let mut f = FoodState::new();
        f.set(99, Some(50.0));
        assert_eq!(f.food, MAX_FOOD);
        assert!(f.saturation <= f.food as f32);
        f.set(-5, None);
        assert_eq!(f.food, 0);
        f.set(10, Some(3.0));
        assert_eq!(f.food, 10);
        assert!((f.saturation - 3.0).abs() < 1e-6);
        assert_eq!(f.exhaustion, 0.0);
    }

    // --- Fase 18B (ROADMAP 18B §4-§5; wiki Cake_2011/Food_2011/
    // Milk_Bucket_2011) --------------------------------------------------

    #[test]
    fn fase18b_cake_slice_values() {
        // Wiki Food_2011 (tabla de comida): pastel = {{hungerbar|12}}
        // de hambre en SEIS usos ({{hungerbar|2}} por uso) y 2.4 de
        // saturación (0.4 por uso).
        let mut f = FoodState::new();
        f.set(10, Some(0.0));
        // Una porción: hambre +2, saturación +0.4.
        assert!(f.eat_cake_slice(false));
        assert_eq!(f.food, 12);
        assert!((f.saturation - 0.4).abs() < 1e-6);
        // Desde hambre 10 hacen EXACTAMENTE 5 porciones para llenar
        // (12→14→16→18→20); el hambre topea en 20 y la saturación
        // no puede superar el hambre resultante.
        let mut eaten = 1;
        while f.food < MAX_FOOD {
            assert!(f.eat_cake_slice(false));
            eaten += 1;
        }
        assert_eq!(eaten, 5, "5 porciones desde hambre 10 hasta llenar");
        assert_eq!(f.food, MAX_FOOD);
        assert!(f.saturation <= f.food as f32);
        // Hambre llena → NO se puede comer más (supervivencia — regla
        // CONGELADA de can_eat; la trivia wiki «media barra de
        // hambre» NO se implementa, desviación documentada).
        assert!(!f.eat_cake_slice(false));
        // Creativo: se come con el hambre llena.
        assert!(f.eat_cake_slice(true));
        assert_eq!(f.food, MAX_FOOD);
    }

    #[test]
    fn fase18b_cake_and_milk_are_not_normal_food() {
        // Ni el pastel ni la leche están en la tabla de comida normal:
        // el pastel NO se come en la mano (wiki Cake_2011: «must be
        // placed ... before being eaten») y la leche NO llena el
        // hambre (wiki Milk_Bucket_2011: «doesn't fill up the hunger
        // bar»). `eat` genérico debe rechazarlos.
        assert!(!is_food(items::CAKE));
        assert!(values(items::CAKE).is_none());
        assert!(!is_food(items::MILK_BUCKET));
        assert!(values(items::MILK_BUCKET).is_none());
        let mut f = FoodState::new();
        f.set(10, None);
        assert!(!f.eat(items::CAKE, false));
        assert!(!f.eat(items::MILK_BUCKET, false));
        assert_eq!(f.food, 10, "el hambre NO cambia");
    }

    // --- Fase 18C (ROADMAP 18C §2; wiki Raw_Fish/Cooked_Fish/Food_2011) ---

    #[test]
    fn fase18c_fish_values() {
        // Wiki Food_2011 (tabla de comida): Raw Fish = hambre 2 /
        // saturación 1.2 (Raw_Fish_2011: «restores {{Hungerbar|2}}»);
        // Cooked Fish = hambre 5 / saturación 6.0 (Cooked_Fish_2011:
        // «restores {{Hungerbar|5}} ... Bread heals for the same as
        // Cooked Fish» — el pan es 5/6.0).
        let raw = values(items::RAW_FISH).expect("Raw Fish es comida");
        assert_eq!(raw.hunger, 2);
        assert!((raw.saturation - 1.2).abs() < 1e-6);
        let cooked = values(items::COOKED_FISH).expect("Cooked Fish es comida");
        assert_eq!(cooked.hunger, 5);
        assert!((cooked.saturation - 6.0).abs() < 1e-6);
        // Comer: crudo +2 de hambre (desde hambre 10).
        let mut f = FoodState::new();
        f.set(10, Some(0.0));
        assert!(f.eat(items::RAW_FISH, false));
        assert_eq!(f.food, 12);
        // Cocido: +5.
        let mut f = FoodState::new();
        f.set(10, Some(0.0));
        assert!(f.eat(items::COOKED_FISH, false));
        assert_eq!(f.food, 15);
    }

    #[test]
    fn fase23_cookie_restaura_1_punto_y_0_2_saturacion() {
        // Wiki Cookie_2011: «The cookie is an edible item … heals 1» y
        // Food_2011: 1 punto de hambre, 0.2 de saturación.
        let v = values(items::COOKIE).expect("Cookie es comida");
        assert_eq!(v.hunger, 1);
        assert!((v.saturation - 0.2).abs() < 1e-6);
        let mut f = FoodState::new();
        f.set(10, Some(0.0));
        assert!(f.eat(items::COOKIE, false));
        assert_eq!(f.food, 11);
        assert!((f.saturation - 0.2).abs() < 1e-6);
        // A hambre llena no se come en supervivencia; en creativo sí.
        f.set(MAX_FOOD, Some(0.0));
        assert!(!f.eat(items::COOKIE, false));
        assert!(f.eat(items::COOKIE, true));
    }

}
