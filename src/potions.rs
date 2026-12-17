//! Fase 15B — Brewing Stand + pociones 1.0 (wiki Brewing 2011 rev
//! 207855, Potion 2011 rev 207754, Glass Bottle 2011 rev 207575,
//! Brewing Stand 2011 rev 207667, Spider 2011 rev 207909).
//!
//! Este módulo concentra:
//! - el grafo de RECETAS de brewing 2011 (tabla congelada en el
//!   ROADMAP 15B §3 — OJO: en 1.0 Spider Eye/Blaze Powder + agua hacen
//!   Mundane, no su efecto directo; wiki History),
//! - [`BrewState`]: el estado de una mesa (1 reactivo + 3 botellas +
//!   progreso; 400 ticks = 20 s por operación — decisión documentada:
//!   la wiki congelada no da cifra),
//! - [`PotionEffects`]: los 4 efectos del jugador (Swiftness, Poison,
//!   Regeneration, Strength) con sus interpretaciones documentadas.
//!
//! Duraciones EXACTAS de la wiki (ticks = 20/s):
//! - Swiftness 3:00 (3600) / Extended 8:00 (9600) / II 1:30 (1800, nivel 2)
//! - Poison 0:45 (900) / Extended 2:00 (2400) / II 0:22 (440)
//! - Regeneration 0:45 (900) / Extended 2:00 (2400) / II 0:22 (440, nivel 2)
//! - Strength 3:00 (3600) / Extended 8:00 (9600) / II 1:30 (1800, nivel 2)

use crate::inventory::Slot;
use crate::items;

/// Un tick de juego = 1/20 s (wiki Technical blocks).
pub const TICKS_PER_SEC: u32 = 20;
/// Ticks por minuto.
pub const MIN: u32 = 60 * TICKS_PER_SEC;

/// Ticks que dura una operación de brewing: 20 s = 400 ticks
/// (decisión documentada — la wiki 2011 congelada no da la cifra; es
/// el estándar vanilla de la época).
pub const BREW_TICKS: u16 = 400;

/// Los 4 efectos de poción que implementa el clon en 15B.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    /// Velocidad: ×(1 + 0.2×nivel) andando Y esprintando
    /// (interpretación documentada — la wiki no da cifra).
    Swiftness,
    /// Veneno: 1 de daño cada 20 ticks, NUNCA baja de 1 HP (wiki:
    /// "reducing the health to 1 at most").
    Poison,
    /// Regeneración: nivel 1 cura 1 HP cada 40 ticks; nivel 2, cada
    /// 20 ticks (interpretación documentada — la wiki solo dice
    /// "Restores health over time"; ambas variantes curan ≈22 HP en
    /// su duración completa).
    Regeneration,
    /// Fuerza: +3 de daño cuerpo a cuerpo por nivel, "with or without
    /// weapons" (wiki — cifra EXACTA: I=+3, II=+6).
    Strength,
    /// Resistencia al fuego (mejora 2; wiki Fire Resistance): inmune al
    /// daño de fuego/lava/mientras arde.
    FireResistance,
    /// Debilidad (mejora 2; wiki Weakness): −4 de daño cuerpo a cuerpo
    /// por nivel.
    Weakness,
    /// Lentitud (mejora 2; wiki Slowness): velocidad ×(1 − 0.15×nivel).
    Slowness,
}

impl Effect {
    /// Nombre original para la IA / volcados.
    pub fn name(self) -> &'static str {
        match self {
            Effect::Swiftness => "speed",
            Effect::Poison => "poison",
            Effect::Regeneration => "regen",
            Effect::Strength => "strength",
            Effect::FireResistance => "fireres",
            Effect::Weakness => "weakness",
            Effect::Slowness => "slowness",
        }
    }
}

/// Info de una bebida CON efecto: (efecto, nivel, duración en ticks).
/// `None` = sin efecto (Water/Awkward/Mundane/Thick) o no bebible.
pub fn potion_info(item: u16) -> Option<(Effect, u8, u32)> {
    match item {
        items::POTION_SWIFTNESS => Some((Effect::Swiftness, 1, 3 * MIN)),
        items::POTION_SWIFTNESS_EXT => Some((Effect::Swiftness, 1, 8 * MIN)),
        items::POTION_SWIFTNESS_II => Some((Effect::Swiftness, 2, MIN + 30 * TICKS_PER_SEC)),
        items::POTION_POISON => Some((Effect::Poison, 1, 45 * TICKS_PER_SEC)),
        items::POTION_POISON_EXT => Some((Effect::Poison, 1, 2 * MIN)),
        items::POTION_POISON_II => Some((Effect::Poison, 2, 22 * TICKS_PER_SEC)),
        items::POTION_REGEN => Some((Effect::Regeneration, 1, 45 * TICKS_PER_SEC)),
        items::POTION_REGEN_EXT => Some((Effect::Regeneration, 1, 2 * MIN)),
        items::POTION_REGEN_II => Some((Effect::Regeneration, 2, 22 * TICKS_PER_SEC)),
        items::POTION_STRENGTH => Some((Effect::Strength, 1, 3 * MIN)),
        items::POTION_STRENGTH_EXT => Some((Effect::Strength, 1, 8 * MIN)),
        items::POTION_STRENGTH_II => Some((Effect::Strength, 2, MIN + 30 * TICKS_PER_SEC)),
        // Mejora 2: efectos 1.0 que faltaban.
        items::POTION_FIRE_RESISTANCE => Some((Effect::FireResistance, 1, 3 * MIN)),
        items::POTION_FIRE_RESISTANCE_EXT => Some((Effect::FireResistance, 1, 8 * MIN)),
        items::POTION_WEAKNESS => Some((Effect::Weakness, 1, 90 * TICKS_PER_SEC)),
        items::POTION_WEAKNESS_EXT => Some((Effect::Weakness, 1, 4 * MIN)),
        items::POTION_SLOWNESS => Some((Effect::Slowness, 1, 90 * TICKS_PER_SEC)),
        items::POTION_SLOWNESS_EXT => Some((Effect::Slowness, 1, 4 * MIN)),
        _ => None,
    }
}

/// ¿La bebida se puede BEBER (tiene efecto)? La Water Bottle no
/// (interpretación documentada: en 1.0 la botella de agua no se bebe).
/// Las SPLASH no son bebibles (se LANZAN — wiki Splash Potion).
/// Fase 16C: la Poción de Curación SÍ se bebe aunque su efecto sea
/// INSTANTÁNEO (no un `Effect` de duración — ver [`instant_heal`]).
pub fn is_drinkable(item: u16) -> bool {
    potion_info(item).is_some()
        || item == items::POTION_HEALING
        || instant_damage(item).is_some()
}

/// --- Fase 16C (wiki Brewing_2011: Potion of Healing "Restores
/// {{healthbar|6}} per potion. Instant"; calibración healthbar con
/// Bow_2011: healthbar|N = N HP) ---
/// HP que cura un trago (efecto INSTANTÁNEO — el enum `Effect` es de
/// duración, así que la curación vive AQUÍ como caso especial; el
/// llamador —`try_drink`/`splash_burst` en main.rs/mobs.rs— aplica el
/// heal al jugador).
pub const HEAL_HP: i32 = 6;

/// ¿La bebida cura INSTANTÁNEAMENTE `HEAL_HP` HP al beberse?
pub fn instant_heal(item: u16) -> Option<i32> {
    if item == items::POTION_HEALING {
        Some(HEAL_HP)
    } else {
        None
    }
}

/// ¿La SPLASH `item` cura instantáneamente al jugador dentro del
/// radio? (wiki Splash Potion: la pólvora solo cambia la APLICACIÓN —
/// lanzada vs bebida; el heal de la splash es PLANO, sin falloff de
/// distancia — documentado; a los mobs no les afecta: la mecánica
/// vanilla de dañar no-muertos-vivos está fuera — ROADMAP 16C §9).
pub fn splash_instant_heal(item: u16) -> Option<i32> {
    splash_source(item).and_then(instant_heal)
}

/// --- Mejora 2 (wiki Harming / Instant Damage) ---
/// HP de daño instantáneo de una poción de Daño (Harming I = 6 HP,
/// Harming II = 12 HP; mismo baremo que la Curación 6 HP de 16C). No es
/// un `Effect` de duración: el llamador lo aplica como caso instantáneo.
pub const HARM_HP: i32 = 6;
pub const HARM_HP_II: i32 = 12;

/// ¿La bebida inflige daño instantáneo? Devuelve el daño en HP.
pub fn instant_damage(item: u16) -> Option<i32> {
    match item {
        items::POTION_HARMING => Some(HARM_HP),
        items::POTION_HARMING_II => Some(HARM_HP_II),
        _ => None,
    }
}

/// Daño instantáneo de una splash de Daño (se aplica en el radio).
pub fn splash_instant_damage(item: u16) -> Option<i32> {
    splash_source(item).and_then(instant_damage)
}

// --- Fase 15C (wiki Splash Potion 2011 + Brewing 2011) -------------

/// Splash → poción BEBIBLE de la misma familia (wiki Brewing: las
/// pociones "can be combined with Gunpowder to create their throwable
/// Splash Potion counterparts"). La dirección inversa (bebible →
/// splash) vive en `BREW_RECIPES` (aristas con pólvora).
pub fn splash_source(item: u16) -> Option<u16> {
    match item {
        items::SPLASH_AWKWARD => Some(items::POTION_AWKWARD),
        items::SPLASH_MUNDANE => Some(items::POTION_MUNDANE),
        items::SPLASH_THICK => Some(items::POTION_THICK),
        items::SPLASH_SWIFTNESS => Some(items::POTION_SWIFTNESS),
        items::SPLASH_SWIFTNESS_EXT => Some(items::POTION_SWIFTNESS_EXT),
        items::SPLASH_SWIFTNESS_II => Some(items::POTION_SWIFTNESS_II),
        items::SPLASH_POISON => Some(items::POTION_POISON),
        items::SPLASH_POISON_EXT => Some(items::POTION_POISON_EXT),
        items::SPLASH_POISON_II => Some(items::POTION_POISON_II),
        items::SPLASH_REGEN => Some(items::POTION_REGEN),
        items::SPLASH_REGEN_EXT => Some(items::POTION_REGEN_EXT),
        items::SPLASH_REGEN_II => Some(items::POTION_REGEN_II),
        items::SPLASH_STRENGTH => Some(items::POTION_STRENGTH),
        items::SPLASH_STRENGTH_EXT => Some(items::POTION_STRENGTH_EXT),
        items::SPLASH_STRENGTH_II => Some(items::POTION_STRENGTH_II),
        // Fase 16C: la splash de Curación (familia de la bebible 244).
        items::SPLASH_HEALING => Some(items::POTION_HEALING),
        // Mejora 2: las 8 splash nuevas.
        items::SPLASH_FIRE_RESISTANCE => Some(items::POTION_FIRE_RESISTANCE),
        items::SPLASH_FIRE_RESISTANCE_EXT => Some(items::POTION_FIRE_RESISTANCE_EXT),
        items::SPLASH_WEAKNESS => Some(items::POTION_WEAKNESS),
        items::SPLASH_WEAKNESS_EXT => Some(items::POTION_WEAKNESS_EXT),
        items::SPLASH_SLOWNESS => Some(items::POTION_SLOWNESS),
        items::SPLASH_SLOWNESS_EXT => Some(items::POTION_SLOWNESS_EXT),
        items::SPLASH_HARMING => Some(items::POTION_HARMING),
        items::SPLASH_HARMING_II => Some(items::POTION_HARMING_II),
        _ => None,
    }
}

/// Info de una splash CON efecto: (efecto, nivel, duración) IDÉNTICOS
/// a su bebible — la pólvora solo cambia la APLICACIÓN (lanzada vs.
/// bebida; wiki Brewing: "Gunpowder affects the application of the
/// potion when used (thrown vs. being consumed by the player)"). Las
/// splash Awkward/Mundane/Thick no tienen efecto (None).
pub fn splash_info(item: u16) -> Option<(Effect, u8, u32)> {
    splash_source(item).and_then(potion_info)
}

/// Color RGB del líquido de cada splash (mismo del icono; lo usa el
/// render del proyectil en el aire).
pub fn splash_color(item: u16) -> [u8; 3] {
    match item {
        items::SPLASH_AWKWARD => [116, 108, 46],
        items::SPLASH_MUNDANE => [128, 128, 128],
        items::SPLASH_THICK => [166, 152, 118],
        items::SPLASH_SWIFTNESS => [232, 222, 92],
        items::SPLASH_SWIFTNESS_EXT => [206, 188, 58],
        items::SPLASH_SWIFTNESS_II => [240, 176, 40],
        items::SPLASH_POISON => [86, 182, 62],
        items::SPLASH_POISON_EXT => [52, 150, 42],
        items::SPLASH_POISON_II => [32, 118, 34],
        items::SPLASH_REGEN => [222, 102, 162],
        items::SPLASH_REGEN_EXT => [198, 72, 130],
        items::SPLASH_REGEN_II => [238, 62, 178],
        items::SPLASH_STRENGTH => [198, 52, 42],
        items::SPLASH_STRENGTH_EXT => [166, 32, 32],
        items::SPLASH_STRENGTH_II => [138, 22, 24],
        // Fase 16C: Curación (mismo rojo claro que el icono; color de
        // aproximación documentada — sin datos de color 2011).
        items::SPLASH_HEALING => [226, 84, 84],
        // Mejora 2: nuevos colores (mismos que sus iconos procedurales).
        items::SPLASH_FIRE_RESISTANCE => [232, 136, 48],
        items::SPLASH_FIRE_RESISTANCE_EXT => [210, 108, 36],
        items::SPLASH_WEAKNESS => [132, 128, 104],
        items::SPLASH_WEAKNESS_EXT => [110, 106, 84],
        items::SPLASH_SLOWNESS => [104, 100, 152],
        items::SPLASH_SLOWNESS_EXT => [82, 78, 126],
        items::SPLASH_HARMING => [128, 42, 136],
        items::SPLASH_HARMING_II => [96, 28, 112],
        _ => [198, 216, 234], // fallback: color de cristal.
    }
}

/// Grafo de recetas de brewing 2011 (ROADMAP 15B §3):
/// `(entrada, reactivo, salida)`. 35 combinaciones con los reactivos
/// obtenibles en el clon. Mundane/Thick quedan terminales (Weakness
/// exige Fermented Spider Eye — la receta 16C es conocida (marrón +
/// azúcar + spider eye, wiki Mushroom_2011) pero su cadena de
/// pociones queda DIFERIDA por alcance — ROADMAP 16C §11). Fase 16C:
/// +3 aristas de Curación (Glistering Melon como reactivo).
pub const BREW_RECIPES: [(u16, u16, u16); 54] = [
    // Primary (Water Bottle + reactivo).
    (
        items::WATER_BOTTLE,
        crate::blocks::NETHER_WART as u16,
        items::POTION_AWKWARD,
    ),
    (items::WATER_BOTTLE, items::REDSTONE, items::POTION_MUNDANE),
    (items::WATER_BOTTLE, items::GLOWSTONE_DUST, items::POTION_THICK),
    (items::WATER_BOTTLE, items::SPIDER_EYE, items::POTION_MUNDANE),
    (items::WATER_BOTTLE, items::BLAZE_POWDER, items::POTION_MUNDANE),
    // Fase 16C (wiki Melon_Slice_2011: Glistering Melon + Water →
    // Mundane — regla base-secundaria de 15B, como Spider Eye/Blaze
    // Powder; + Awkward → Potion of Healing).
    (items::WATER_BOTTLE, items::GLISTERING_MELON, items::POTION_MUNDANE),
    (items::POTION_AWKWARD, items::GLISTERING_MELON, items::POTION_HEALING),
    // Secondary (Awkward + reactivo).
    (items::POTION_AWKWARD, items::SUGAR, items::POTION_SWIFTNESS),
    (items::POTION_AWKWARD, items::SPIDER_EYE, items::POTION_POISON),
    (items::POTION_AWKWARD, items::GHAST_TEAR, items::POTION_REGEN),
    (items::POTION_AWKWARD, items::BLAZE_POWDER, items::POTION_STRENGTH),
    // Tertiary extendidas (Redstone).
    (items::POTION_SWIFTNESS, items::REDSTONE, items::POTION_SWIFTNESS_EXT),
    (items::POTION_POISON, items::REDSTONE, items::POTION_POISON_EXT),
    (items::POTION_REGEN, items::REDSTONE, items::POTION_REGEN_EXT),
    (items::POTION_STRENGTH, items::REDSTONE, items::POTION_STRENGTH_EXT),
    // Tertiary mejoradas (Glowstone).
    (items::POTION_SWIFTNESS, items::GLOWSTONE_DUST, items::POTION_SWIFTNESS_II),
    (items::POTION_POISON, items::GLOWSTONE_DUST, items::POTION_POISON_II),
    (items::POTION_REGEN, items::GLOWSTONE_DUST, items::POTION_REGEN_II),
    (items::POTION_STRENGTH, items::GLOWSTONE_DUST, items::POTION_STRENGTH_II),
    // Fase 15C — Splash (wiki Brewing 2011: "Throwable Splash Potions
    // … brewed by placing gunpowder and any potion together in a
    // brewing stand"; las 15 pociones —primarias, secundarias y
    // terciarias— "can be combined with Gunpowder to create their
    // throwable Splash Potion counterparts"). INVÁLIDO (documentado):
    // Water Bottle + pólvora (el agua no se lanza), splash + pólvora
    // (terminal) y Glass Bottle + pólvora.
    (items::POTION_AWKWARD, items::GUNPOWDER, items::SPLASH_AWKWARD),
    (items::POTION_MUNDANE, items::GUNPOWDER, items::SPLASH_MUNDANE),
    (items::POTION_THICK, items::GUNPOWDER, items::SPLASH_THICK),
    (items::POTION_SWIFTNESS, items::GUNPOWDER, items::SPLASH_SWIFTNESS),
    (
        items::POTION_SWIFTNESS_EXT,
        items::GUNPOWDER,
        items::SPLASH_SWIFTNESS_EXT
    ),
    (
        items::POTION_SWIFTNESS_II,
        items::GUNPOWDER,
        items::SPLASH_SWIFTNESS_II
    ),
    (items::POTION_POISON, items::GUNPOWDER, items::SPLASH_POISON),
    (items::POTION_POISON_EXT, items::GUNPOWDER, items::SPLASH_POISON_EXT),
    (items::POTION_POISON_II, items::GUNPOWDER, items::SPLASH_POISON_II),
    (items::POTION_REGEN, items::GUNPOWDER, items::SPLASH_REGEN),
    (items::POTION_REGEN_EXT, items::GUNPOWDER, items::SPLASH_REGEN_EXT),
    (
        items::POTION_REGEN_II,
        items::GUNPOWDER,
        items::SPLASH_REGEN_II
    ),
    (items::POTION_STRENGTH, items::GUNPOWDER, items::SPLASH_STRENGTH),
    (
        items::POTION_STRENGTH_EXT,
        items::GUNPOWDER,
        items::SPLASH_STRENGTH_EXT
    ),
    (
        items::POTION_STRENGTH_II,
        items::GUNPOWDER,
        items::SPLASH_STRENGTH_II
    ),
    // Fase 16C: la splash de Curación (wiki Brewing 2011: todas las
    // pociones "can be combined with Gunpowder").
    (items::POTION_HEALING, items::GUNPOWDER, items::SPLASH_HEALING),
    // --- Mejora 2 (wiki Brewing 2011): recetas de Fire Resistance,
    // Weakness, Slowness, Harming y sus variantes/splash ---
    (items::WATER_BOTTLE, items::MAGMA_CREAM, items::POTION_MUNDANE),
    (items::WATER_BOTTLE, items::FERMENTED_SPIDER_EYE, items::POTION_WEAKNESS),
    (items::POTION_AWKWARD, items::MAGMA_CREAM, items::POTION_FIRE_RESISTANCE),
    (items::POTION_SWIFTNESS, items::FERMENTED_SPIDER_EYE, items::POTION_SLOWNESS),
    (
        items::POTION_SWIFTNESS_EXT,
        items::FERMENTED_SPIDER_EYE,
        items::POTION_SLOWNESS_EXT,
    ),
    (items::POTION_HEALING, items::FERMENTED_SPIDER_EYE, items::POTION_HARMING),
    (items::POTION_POISON, items::FERMENTED_SPIDER_EYE, items::POTION_HARMING),
    (items::POTION_HARMING, items::GLOWSTONE_DUST, items::POTION_HARMING_II),
    (items::POTION_FIRE_RESISTANCE, items::REDSTONE, items::POTION_FIRE_RESISTANCE_EXT),
    (items::POTION_WEAKNESS, items::REDSTONE, items::POTION_WEAKNESS_EXT),
    (items::POTION_SLOWNESS, items::REDSTONE, items::POTION_SLOWNESS_EXT),
    (items::POTION_FIRE_RESISTANCE, items::GUNPOWDER, items::SPLASH_FIRE_RESISTANCE),
    (
        items::POTION_FIRE_RESISTANCE_EXT,
        items::GUNPOWDER,
        items::SPLASH_FIRE_RESISTANCE_EXT,
    ),
    (items::POTION_WEAKNESS, items::GUNPOWDER, items::SPLASH_WEAKNESS),
    (items::POTION_WEAKNESS_EXT, items::GUNPOWDER, items::SPLASH_WEAKNESS_EXT),
    (items::POTION_SLOWNESS, items::GUNPOWDER, items::SPLASH_SLOWNESS),
    (items::POTION_SLOWNESS_EXT, items::GUNPOWDER, items::SPLASH_SLOWNESS_EXT),
    (items::POTION_HARMING, items::GUNPOWDER, items::SPLASH_HARMING),
    (items::POTION_HARMING_II, items::GUNPOWDER, items::SPLASH_HARMING_II),
];

/// Salida de destilar `reactive` en la botella `input` (None = receta
/// inválida: la mesa no progresa contra esa botella).
pub fn brew_output(input: u16, reagent: u16) -> Option<u16> {
    BREW_RECIPES
        .iter()
        .find(|(i, r, _)| *i == input && *r == reagent)
        .map(|(_, _, o)| *o)
}

/// ¿El par (reactivo, botella) tiene receta válida Y los dos ítems
/// existen? (Wiki: la mesa solo progreso si hay reactivo arriba y
/// botellas válidas abajo.)
pub fn valid_pair(reagent: &Slot, bottle: &Slot) -> bool {
    if reagent.is_empty() || bottle.is_empty() {
        return false;
    }
    brew_output(bottle.item, reagent.item).is_some()
}

/// Estado de UNA Brewing Stand (wiki Brewing Stand: "The Brewing
/// Stand interface has 4 slots. The bottom 3 slots are for glass
/// bottles … The upper slot is used to brew an ingredient").
#[derive(Clone, Debug)]
pub struct BrewState {
    /// Ranura superior: el reactivo.
    pub ingredient: Slot,
    /// Ranuras inferiores: hasta 3 botellas (poción o agua).
    pub bottles: [Slot; 3],
    /// Progreso de la operación actual en ticks (0..BREW_TICKS).
    pub progress: u16,
}

impl BrewState {
    pub fn new() -> BrewState {
        BrewState {
            ingredient: Slot::EMPTY,
            bottles: [Slot::EMPTY; 3],
            progress: 0,
        }
    }

    /// ¿Hay alguna botella con receta válida para el reactivo actual?
    pub fn valid_count(&self) -> usize {
        if self.ingredient.is_empty() {
            return 0;
        }
        self.valid_bottles()
    }

    fn valid_bottles(&self) -> usize {
        self.bottles
            .iter()
            .filter(|b| valid_pair(&self.ingredient, b))
            .count()
    }

    /// Un tick de la mesa (20 Hz). Devuelve true si una operación se
    /// COMPLETÓ este tick. Wiki: "As long as at least one of the three
    /// bottom spaces is filled, the brewing will continue … however, if
    /// the reagent is removed, or the bottom 3 slots are emptied at any
    /// time during the process, the process will stop and nothing will
    /// have been brewed" → sin receta válida el progreso se REINICIA.
    /// Wiki Trivia: "Only 1 ingredient is needed to brew into up to 3
    /// potions" → 1 unidad de reactivo destila TODAS las botellas
    /// válidas a la vez.
    pub fn tick(&mut self) -> bool {
        if self.valid_count() == 0 {
            self.progress = 0;
            return false;
        }
        self.progress += 1;
        if self.progress < BREW_TICKS {
            return false;
        }
        // Operación completada: cada botella válida → su salida; el
        // reactivo se consume 1 (wiki: "The reagent is consumed").
        for b in self.bottles.iter_mut() {
            if let Some(out) = brew_output(b.item, self.ingredient.item) {
                b.item = out;
                b.dur = 0;
                b.ench = 0;
            }
        }
        self.ingredient.count = self.ingredient.count.saturating_sub(1);
        if self.ingredient.count == 0 {
            self.ingredient = Slot::EMPTY;
        }
        self.progress = 0;
        true
    }

    /// Porcentaje de progreso (0..100) para la GUI/IA.
    pub fn progress_pct(&self) -> u32 {
        (self.progress as u32 * 100) / BREW_TICKS as u32
    }
}

/// Los efectos activos del jugador: `(nivel, ticks restantes)` por
/// efecto. Se tickean a 20 Hz desde `tick_effects` (main.rs).
#[derive(Clone, Debug, Default)]
pub struct PotionEffects {
    pub speed: Option<(u8, u32)>,
    pub poison: Option<(u8, u32)>,
    pub regen: Option<(u8, u32)>,
    pub strength: Option<(u8, u32)>,
    /// Mejora 2: nuevos efectos temporales (se persisten en la
    /// extensión v23; `pack()` de 20 B conserva el layout v16).
    pub fire_resistance: Option<(u8, u32)>,
    pub weakness: Option<(u8, u32)>,
    pub slowness: Option<(u8, u32)>,
}

/// Periodo de daño del veneno: 1 HP cada 20 ticks (1 s).
pub const POISON_PERIOD: u32 = 20;
/// Periodo de curación de Regeneración I: 1 HP cada 40 ticks (2 s).
pub const REGEN_PERIOD_1: u32 = 40;
/// Periodo de curación de Regeneración II: 1 HP cada 20 ticks (1 s).
pub const REGEN_PERIOD_2: u32 = 20;

impl PotionEffects {
    /// Vacía todos los efectos (al morir/respawn — documentado).
    pub fn clear(&mut self) {
        *self = PotionEffects::default();
    }

    /// Aplica (REFRESCA) un efecto: los ticks restantes pasan a los de
    /// la poción (interpretación documentada — vanilla renueva la
    /// duración al beber).
    pub fn apply(&mut self, effect: Effect, level: u8, ticks: u32) {
        let slot = match effect {
            Effect::Swiftness => &mut self.speed,
            Effect::Poison => &mut self.poison,
            Effect::Regeneration => &mut self.regen,
            Effect::Strength => &mut self.strength,
            Effect::FireResistance => &mut self.fire_resistance,
            Effect::Weakness => &mut self.weakness,
            Effect::Slowness => &mut self.slowness,
        };
        *slot = Some((level, ticks));
    }

    /// Bebe la bebida `item`: aplica su efecto si lo tiene. Devuelve
    /// false si no bebible con efecto (Water/Awkward/Mundane/Thick).
    pub fn drink(&mut self, item: u16) -> bool {
        match potion_info(item) {
            Some((effect, level, ticks)) => {
                self.apply(effect, level, ticks);
                true
            }
            None => false,
        }
    }

    /// Un tick (20 Hz) de los efectos. Decrementa contadores y
    /// devuelve `(daño_de_veneno, curación_regen)` que el llamador
    /// aplica al jugador (el VENENO nunca mata: el llamador fija el
    /// suelo en 1 HP — wiki). El efecto caduca al llegar a 0.
    pub fn tick(&mut self) -> (i32, i32) {
        let mut dmg = 0i32;
        let mut heal = 0i32;
        // Veneno: 1 de daño cada POISON_PERIOD ticks mientras siga
        // activo (el contador ya decrementado marca el pulso).
        if let Some((_, rem)) = &mut self.poison {
            *rem = rem.saturating_sub(1);
            if *rem > 0 && *rem % POISON_PERIOD == 0 {
                dmg += 1;
            }
            if *rem == 0 {
                self.poison = None;
            }
        }
        // Regeneración: 1 HP cada REGEN_PERIOD_{1,2} ticks.
        if let Some((lvl, rem)) = &mut self.regen {
            *rem = rem.saturating_sub(1);
            let period = if *lvl >= 2 { REGEN_PERIOD_2 } else { REGEN_PERIOD_1 };
            if *rem > 0 && *rem % period == 0 {
                heal += 1;
            }
            if *rem == 0 {
                self.regen = None;
            }
        }
        // Swiftness y Strength: solo caducan.
        if let Some((_, rem)) = &mut self.speed {
            *rem = rem.saturating_sub(1);
            if *rem == 0 {
                self.speed = None;
            }
        }
        if let Some((_, rem)) = &mut self.strength {
            *rem = rem.saturating_sub(1);
            if *rem == 0 {
                self.strength = None;
            }
        }
        for slot in [
            &mut self.fire_resistance,
            &mut self.weakness,
            &mut self.slowness,
        ] {
            if let Some((_, rem)) = slot {
                *rem = rem.saturating_sub(1);
                if *rem == 0 {
                    *slot = None;
                }
            }
        }
        (dmg, heal)
    }

    /// Multiplicador de velocidad horizontal: ×(1 + 0.2×nivel)
    /// (interpretación documentada — la wiki no da cifra).
    pub fn speed_mult(&self) -> f32 {
        let swift = match self.speed {
            Some((lvl, _)) => 1.0 + 0.2 * lvl as f32,
            None => 1.0,
        };
        // Mejora 2 (wiki Slowness): −15% de velocidad por nivel.
        let slow = match self.slowness {
            Some((lvl, _)) => (1.0 - 0.15 * lvl as f32).max(0.0),
            None => 1.0,
        };
        swift * slow
    }

    /// Bono de daño cuerpo a cuerpo: +3×nivel (wiki Strength:
    /// "Adds 3 damage … with or without weapons"; II = +6).
    pub fn strength_bonus(&self) -> i32 {
        match self.strength {
            Some((lvl, _)) => 3 * lvl as i32,
            None => 0,
        }
    }

    /// Penalización de daño cuerpo a cuerpo por Debilidad (mejora 2;
    /// wiki Weakness: −4 por nivel).
    pub fn weakness_penalty(&self) -> i32 {
        match self.weakness {
            Some((lvl, _)) => 4 * lvl as i32,
            None => 0,
        }
    }

    /// Bono/penalización neta de fuerza para el cálculo de melee.
    pub fn melee_bonus(&self) -> i32 {
        self.strength_bonus() - self.weakness_penalty()
    }

    /// ¿Resistencia al fuego activa? (inmune a daño de fuego/lava).
    pub fn fire_resistant(&self) -> bool {
        self.fire_resistance.is_some()
    }

    /// Ticks restantes de un efecto (0 = inactivo).
    pub fn remaining(&self, effect: Effect) -> u32 {
        match effect {
            Effect::Swiftness => self.speed.map(|(_, t)| t).unwrap_or(0),
            Effect::Poison => self.poison.map(|(_, t)| t).unwrap_or(0),
            Effect::Regeneration => self.regen.map(|(_, t)| t).unwrap_or(0),
            Effect::Strength => self.strength.map(|(_, t)| t).unwrap_or(0),
            Effect::FireResistance => self.fire_resistance.map(|(_, t)| t).unwrap_or(0),
            Effect::Weakness => self.weakness.map(|(_, t)| t).unwrap_or(0),
            Effect::Slowness => self.slowness.map(|(_, t)| t).unwrap_or(0),
        }
    }

    /// ¿Sin efectos activos? (Fase 15C: el tick de mobs lo usa para
    /// saltar mobs sin pociones).
    pub fn is_empty(&self) -> bool {
        self.speed.is_none()
            && self.poison.is_none()
            && self.regen.is_none()
            && self.strength.is_none()
            && self.fire_resistance.is_none()
            && self.weakness.is_none()
            && self.slowness.is_none()
    }

    /// Volcado para la IA (`effects`): "speed=180s(lvl2) poison=0 …".
    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = [
            Effect::Swiftness,
            Effect::Poison,
            Effect::Regeneration,
            Effect::Strength,
        ]
        .iter()
        .map(|e| {
            let lvl = match e {
                Effect::Swiftness => self.speed.map(|(l, _)| l),
                Effect::Poison => self.poison.map(|(l, _)| l),
                Effect::Regeneration => self.regen.map(|(l, _)| l),
                Effect::Strength => self.strength.map(|(l, _)| l),
                _ => None,
            };
            match lvl {
                Some(l) => format!(
                    "{}={}s(lvl{})",
                    e.name(),
                    self.remaining(*e) / TICKS_PER_SEC,
                    l
                ),
                None => format!("{}=off", e.name()),
            }
        })
        .collect();
        // Mejora 2: los nuevos efectos sólo se añaden si están activos,
        // preservando el texto histórico cuando no lo están.
        for e in [Effect::FireResistance, Effect::Weakness, Effect::Slowness] {
            if let Some((l, _)) = match e {
                Effect::FireResistance => self.fire_resistance,
                Effect::Weakness => self.weakness,
                Effect::Slowness => self.slowness,
                _ => None,
            } {
                parts.push(format!(
                    "{}={}s(lvl{})",
                    e.name(),
                    self.remaining(e) / TICKS_PER_SEC,
                    l
                ));
            }
        }
        parts.join(" ")
    }

    /// Pack para el guardado v16: 4×(nivel u8 + ticks u32) = 20 B.
    /// Los efectos inactivos se guardan como (0, 0).
    pub fn pack(&self) -> [u8; 20] {
        let mut out = [0u8; 20];
        for (i, e) in [
            Effect::Swiftness,
            Effect::Poison,
            Effect::Regeneration,
            Effect::Strength,
        ]
        .iter()
        .enumerate()
        {
            let cur = match e {
                Effect::Swiftness => self.speed,
                Effect::Poison => self.poison,
                Effect::Regeneration => self.regen,
                Effect::Strength => self.strength,
                _ => None,
            };
            if let Some((lvl, ticks)) = cur {
                out[i * 5] = lvl;
                out[i * 5 + 1..i * 5 + 5].copy_from_slice(&ticks.to_le_bytes());
            }
        }
        out
    }

    /// Unpack del guardado v16 (inverso de [`PotionEffects::pack`]).
    pub fn unpack(buf: [u8; 20]) -> PotionEffects {
        let mut eff = PotionEffects::default();
        for (i, e) in [
            Effect::Swiftness,
            Effect::Poison,
            Effect::Regeneration,
            Effect::Strength,
        ]
        .iter()
        .enumerate()
        {
            let lvl = buf[i * 5];
            if lvl > 0 {
                let ticks =
                    u32::from_le_bytes(buf[i * 5 + 1..i * 5 + 5].try_into().unwrap());
                eff.apply(*e, lvl, ticks);
            }
        }
        eff
    }

    /// ¿Hay alguno de los efectos nuevos (mejora 2) activo? Gobierna si
    /// el guardado v23 necesita escribir su extensión.
    pub fn has_extra(&self) -> bool {
        self.fire_resistance.is_some()
            || self.weakness.is_some()
            || self.slowness.is_some()
    }

    /// Pack de los 3 efectos nuevos para la extensión v23: 3×(nivel u8 +
    /// ticks u32) = 15 B (Fire Resistance, Weakness, Slowness).
    pub fn pack_extra(&self) -> [u8; 15] {
        let mut out = [0u8; 15];
        for (i, cur) in [
            self.fire_resistance,
            self.weakness,
            self.slowness,
        ]
        .iter()
        .enumerate()
        {
            if let Some((lvl, ticks)) = cur {
                out[i * 5] = *lvl;
                out[i * 5 + 1..i * 5 + 5].copy_from_slice(&ticks.to_le_bytes());
            }
        }
        out
    }

    /// Unpack de los 3 efectos nuevos (inverso de `pack_extra`).
    pub fn unpack_extra(&mut self, buf: [u8; 15]) {
        for (i, e) in [Effect::FireResistance, Effect::Weakness, Effect::Slowness]
            .iter()
            .enumerate()
        {
            let lvl = buf[i * 5];
            if lvl > 0 {
                let ticks =
                    u32::from_le_bytes(buf[i * 5 + 1..i * 5 + 5].try_into().unwrap());
                self.apply(*e, lvl, ticks);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(item: u16, n: u8) -> Slot {
        Slot::of(item, n)
    }

    // -- Grafo de recetas 2011 -----------------------------------------

    #[test]
    fn primary_recipes_desde_agua() {
        // Wiki Brewing 2011 Primary (en 1.0 varios reactivos hacen
        // Mundane al ir directos a agua — wiki History).
        assert_eq!(
            brew_output(items::WATER_BOTTLE, crate::blocks::NETHER_WART as u16),
            Some(items::POTION_AWKWARD)
        );
        assert_eq!(
            brew_output(items::WATER_BOTTLE, items::REDSTONE),
            Some(items::POTION_MUNDANE)
        );
        assert_eq!(
            brew_output(items::WATER_BOTTLE, items::GLOWSTONE_DUST),
            Some(items::POTION_THICK)
        );
        assert_eq!(
            brew_output(items::WATER_BOTTLE, items::SPIDER_EYE),
            Some(items::POTION_MUNDANE),
            "wiki History 1.9pre4+: Spider Eye + agua = Mundane"
        );
        assert_eq!(
            brew_output(items::WATER_BOTTLE, items::BLAZE_POWDER),
            Some(items::POTION_MUNDANE)
        );
    }

    #[test]
    fn secondary_recipes_desde_awkward() {
        assert_eq!(
            brew_output(items::POTION_AWKWARD, items::SUGAR),
            Some(items::POTION_SWIFTNESS)
        );
        assert_eq!(
            brew_output(items::POTION_AWKWARD, items::SPIDER_EYE),
            Some(items::POTION_POISON)
        );
        assert_eq!(
            brew_output(items::POTION_AWKWARD, items::GHAST_TEAR),
            Some(items::POTION_REGEN)
        );
        assert_eq!(
            brew_output(items::POTION_AWKWARD, items::BLAZE_POWDER),
            Some(items::POTION_STRENGTH)
        );
    }

    #[test]
    fn tertiary_extendidas_y_mejoradas() {
        assert_eq!(
            brew_output(items::POTION_SWIFTNESS, items::REDSTONE),
            Some(items::POTION_SWIFTNESS_EXT)
        );
        assert_eq!(
            brew_output(items::POTION_SWIFTNESS, items::GLOWSTONE_DUST),
            Some(items::POTION_SWIFTNESS_II)
        );
        assert_eq!(
            brew_output(items::POTION_POISON, items::REDSTONE),
            Some(items::POTION_POISON_EXT)
        );
        assert_eq!(
            brew_output(items::POTION_POISON, items::GLOWSTONE_DUST),
            Some(items::POTION_POISON_II)
        );
        assert_eq!(
            brew_output(items::POTION_REGEN, items::REDSTONE),
            Some(items::POTION_REGEN_EXT)
        );
        assert_eq!(
            brew_output(items::POTION_REGEN, items::GLOWSTONE_DUST),
            Some(items::POTION_REGEN_II)
        );
        assert_eq!(
            brew_output(items::POTION_STRENGTH, items::REDSTONE),
            Some(items::POTION_STRENGTH_EXT)
        );
        assert_eq!(
            brew_output(items::POTION_STRENGTH, items::GLOWSTONE_DUST),
            Some(items::POTION_STRENGTH_II)
        );
    }

    #[test]
    fn combinaciones_invalidas() {
        // Azúcar sobre agua: NO hay receta (el sugar va sobre Awkward).
        assert_eq!(brew_output(items::WATER_BOTTLE, items::SUGAR), None);
        // Awkward NO se puede mejorar (solo las secundarias).
        assert_eq!(brew_output(items::POTION_AWKWARD, items::REDSTONE), None);
        assert_eq!(brew_output(items::POTION_AWKWARD, items::GLOWSTONE_DUST), None);
        // Mundane/Thick son terminales en el clon (Weakness fuera).
        assert_eq!(brew_output(items::POTION_MUNDANE, items::REDSTONE), None);
        assert_eq!(brew_output(items::POTION_THICK, items::GLOWSTONE_DUST), None);
        // Una poción ya mejorada no reacciona.
        assert_eq!(brew_output(items::POTION_SWIFTNESS_II, items::REDSTONE), None);
    }

    // -- Duraciones exactas de la wiki ----------------------------------

    #[test]
    fn duraciones_wiki() {
        assert_eq!(potion_info(items::POTION_SWIFTNESS), Some((Effect::Swiftness, 1, 3600)));
        assert_eq!(potion_info(items::POTION_SWIFTNESS_EXT), Some((Effect::Swiftness, 1, 9600)));
        assert_eq!(potion_info(items::POTION_SWIFTNESS_II), Some((Effect::Swiftness, 2, 1800)));
        assert_eq!(potion_info(items::POTION_POISON), Some((Effect::Poison, 1, 900)));
        assert_eq!(potion_info(items::POTION_POISON_EXT), Some((Effect::Poison, 1, 2400)));
        assert_eq!(potion_info(items::POTION_POISON_II), Some((Effect::Poison, 2, 440)));
        assert_eq!(potion_info(items::POTION_REGEN), Some((Effect::Regeneration, 1, 900)));
        assert_eq!(potion_info(items::POTION_REGEN_EXT), Some((Effect::Regeneration, 1, 2400)));
        assert_eq!(potion_info(items::POTION_REGEN_II), Some((Effect::Regeneration, 2, 440)));
        assert_eq!(potion_info(items::POTION_STRENGTH), Some((Effect::Strength, 1, 3600)));
        assert_eq!(potion_info(items::POTION_STRENGTH_EXT), Some((Effect::Strength, 1, 9600)));
        assert_eq!(potion_info(items::POTION_STRENGTH_II), Some((Effect::Strength, 2, 1800)));
        // Sin efecto: agua y bases.
        assert_eq!(potion_info(items::WATER_BOTTLE), None);
        assert_eq!(potion_info(items::POTION_AWKWARD), None);
        assert_eq!(potion_info(items::POTION_MUNDANE), None);
        assert_eq!(potion_info(items::POTION_THICK), None);
        assert!(!is_drinkable(items::WATER_BOTTLE));
        assert!(is_drinkable(items::POTION_POISON));
    }

    // -- BrewState ------------------------------------------------------

    #[test]
    fn brew_completo_en_400_ticks() {
        let mut st = BrewState::new();
        st.ingredient = slot(crate::blocks::NETHER_WART as u16, 1);
        st.bottles[0] = slot(items::WATER_BOTTLE, 1);
        st.bottles[1] = slot(items::WATER_BOTTLE, 1);
        st.bottles[2] = Slot::EMPTY;
        // 399 ticks: todavía no termina.
        for _ in 0..399 {
            assert!(!st.tick());
        }
        assert_eq!(st.progress, 399);
        // El tick 400 completa: las 2 botellas válidas → Awkward y el
        // reactivo se consume 1 ("Only 1 ingredient is needed to brew
        // into up to 3 potions" — wiki Trivia).
        assert!(st.tick());
        assert_eq!(st.bottles[0].item, items::POTION_AWKWARD);
        assert_eq!(st.bottles[1].item, items::POTION_AWKWARD);
        assert!(st.bottles[2].is_empty());
        assert!(st.ingredient.is_empty(), "el reactivo se consumió");
        assert_eq!(st.progress, 0);
    }

    #[test]
    fn brew_invalido_no_progesa() {
        let mut st = BrewState::new();
        st.ingredient = slot(items::SUGAR, 1);
        st.bottles[0] = slot(items::WATER_BOTTLE, 1);
        for _ in 0..1000 {
            assert!(!st.tick());
        }
        assert_eq!(st.progress, 0, "sin receta válida el progreso es 0");
        assert_eq!(st.bottles[0].item, items::WATER_BOTTLE);
    }

    #[test]
    fn brew_se_detiene_si_se_retira_el_reactivo() {
        // Wiki: "if the reagent is removed … during the process, the
        // process will stop and nothing will have been brewed".
        let mut st = BrewState::new();
        st.ingredient = slot(crate::blocks::NETHER_WART as u16, 2);
        st.bottles[0] = slot(items::WATER_BOTTLE, 1);
        for _ in 0..200 {
            st.tick();
        }
        assert_eq!(st.progress, 200);
        st.ingredient = Slot::EMPTY;
        st.tick();
        assert_eq!(st.progress, 0, "el progreso se reinicia");
        for _ in 0..400 {
            st.tick();
        }
        assert_eq!(st.bottles[0].item, items::WATER_BOTTLE, "nada destilado");
    }

    #[test]
    fn brew_mezcla_de_botellas_validas_e_invalidas() {
        // 1 Swiftness + redstone solo transforma la que tiene receta.
        let mut st = BrewState::new();
        st.ingredient = slot(items::REDSTONE, 3);
        st.bottles[0] = slot(items::POTION_SWIFTNESS, 1);
        st.bottles[1] = slot(items::POTION_POISON, 1); // también válida
        st.bottles[2] = slot(items::POTION_AWKWARD, 1); // NO válida
        for _ in 0..400 {
            st.tick();
        }
        assert_eq!(st.bottles[0].item, items::POTION_SWIFTNESS_EXT);
        assert_eq!(st.bottles[1].item, items::POTION_POISON_EXT);
        assert_eq!(st.bottles[2].item, items::POTION_AWKWARD, "sin receta: intacta");
        assert_eq!(st.ingredient.count, 2, "se consumió 1 de 3");
        assert_eq!(st.progress_pct(), 0);
    }

    // -- Efectos ---------------------------------------------------------

    #[test]
    fn drink_refresca_efecto() {
        let mut eff = PotionEffects::default();
        assert!(eff.drink(items::POTION_STRENGTH));
        assert_eq!(eff.strength, Some((1, 3600)));
        // Beber otra de la misma familia REFRESCA (documentado).
        eff.drink(items::POTION_STRENGTH_EXT);
        assert_eq!(eff.strength, Some((1, 9600)));
        // La Water Bottle no se bebe.
        assert!(!eff.drink(items::WATER_BOTTLE));
        // Awkward tampoco tiene efecto.
        assert!(!eff.drink(items::POTION_AWKWARD));
    }

    #[test]
    fn speed_mult_y_strength_bonus() {
        let mut eff = PotionEffects::default();
        assert!((eff.speed_mult() - 1.0).abs() < 1e-6);
        assert_eq!(eff.strength_bonus(), 0);
        eff.apply(Effect::Swiftness, 1, 100);
        eff.apply(Effect::Strength, 1, 100);
        assert!((eff.speed_mult() - 1.2).abs() < 1e-6, "nivel 1 = ×1.2");
        assert_eq!(eff.strength_bonus(), 3, "wiki: +3 daño");
        eff.apply(Effect::Swiftness, 2, 100);
        eff.apply(Effect::Strength, 2, 100);
        assert!((eff.speed_mult() - 1.4).abs() < 1e-6, "nivel 2 = ×1.4");
        assert_eq!(eff.strength_bonus(), 6, "wiki II: +6 daño");
    }

    #[test]
    fn poison_pulsos_y_caducidad() {
        let mut eff = PotionEffects::default();
        eff.apply(Effect::Poison, 1, 900); // 0:45 = 900 ticks
        let mut total = 0;
        for _ in 0..900 {
            let (d, _) = eff.tick();
            total += d;
        }
        // Pulso cada 20 ticks mientras esté activo: rem = 880, 860,
        // ..., 20 → 44 daños.
        assert!(total >= 40 && total <= 45, "daños de veneno = {total}");
        assert!(eff.poison.is_none(), "el efecto caducó a los 900 ticks");
    }

    #[test]
    fn regen_periodos_por_nivel() {
        let mut eff = PotionEffects::default();
        eff.apply(Effect::Regeneration, 1, 900); // 0:45
        let mut heal1 = 0;
        for _ in 0..900 {
            let (_, h) = eff.tick();
            heal1 += h;
        }
        // 1 HP cada 40 ticks → ~22 curaciones en 900 ticks.
        assert!(heal1 >= 20 && heal1 <= 23, "regen I curó {heal1}");
        let mut eff = PotionEffects::default();
        eff.apply(Effect::Regeneration, 2, 440); // 0:22
        let mut heal2 = 0;
        for _ in 0..440 {
            let (_, h) = eff.tick();
            heal2 += h;
        }
        // 1 HP cada 20 ticks → ~22 curaciones.
        assert!(heal2 >= 20 && heal2 <= 22, "regen II curó {heal2}");
    }

    #[test]
    fn clear_y_describe() {
        let mut eff = PotionEffects::default();
        eff.drink(items::POTION_SWIFTNESS_II);
        eff.drink(items::POTION_POISON);
        let d = eff.describe();
        // Swiftness II dura 1:30 = 90 s = 1800 ticks (wiki 2011).
        assert!(d.contains("speed=90s(lvl2)"), "describe = {d}");
        // Poison I dura 0:45 = 45 s.
        assert!(d.contains("poison=45s(lvl1)"));
        assert!(d.contains("regen=off") && d.contains("strength=off"));
        eff.clear();
        assert_eq!(eff.remaining(Effect::Swiftness), 0);
        assert!(eff.speed.is_none() && eff.poison.is_none());
    }

    #[test]
    fn pack_unpack_roundtrip() {
        let mut eff = PotionEffects::default();
        eff.apply(Effect::Swiftness, 2, 1800);
        eff.apply(Effect::Strength, 1, 3600);
        let buf = eff.pack();
        let eff2 = PotionEffects::unpack(buf);
        assert_eq!(eff2.speed, Some((2, 1800)));
        assert_eq!(eff2.strength, Some((1, 3600)));
        assert!(eff2.poison.is_none() && eff2.regen.is_none());
        // Vacío → todo off.
        let eff3 = PotionEffects::unpack(PotionEffects::default().pack());
        assert_eq!(eff3.describe(), "speed=off poison=off regen=off strength=off");
    }

    // -- Fase 15C (wiki Splash Potion 2011 + Brewing 2011) -----------

    #[test]
    fn fase15c_grafo_splash_con_gunpowder() {
        // Wiki Brewing 2011: "All primary/secondary/tertiary potions
        // ... can be combined with Gunpowder to create their throwable
        // Splash Potion counterparts" → 16 aristas con pólvora
        // (15 de 15C + Curación de 16C + 8 de la mejora 2); grafo total
        // 54 recetas (35 previas + 19 de mejora 2).
        assert_eq!(BREW_RECIPES.len(), 54);
        let gunpowder_edges: Vec<_> = BREW_RECIPES
            .iter()
            .filter(|(_, r, _)| *r == items::GUNPOWDER)
            .collect();
        assert_eq!(gunpowder_edges.len(), 24, "24 aristas con pólvora");
        // Cada una de las 16 pociones bebibles tiene su splash.
        for &(entrada, _, salida) in gunpowder_edges.iter() {
            assert!(
                items::is_potion(*entrada),
                "entrada {} no es una poción bebible",
                entrada
            );
            assert!(
                items::is_splash_potion(*salida),
                "salida {} no es una splash",
                salida
            );
            // La arista respeta el mapeo splash_source.
            assert_eq!(splash_source(*salida), Some(*entrada));
        }
        // Las 16 splash cubiertas (ninguna repetida).
        let mut salidas: Vec<u16> = gunpowder_edges.iter().map(|(_, _, s)| *s).collect();
        salidas.sort_unstable();
        let mut expected = items::SPLASH_ITEMS.to_vec();
        expected.sort_unstable();
        assert_eq!(salidas, expected);
    }

    #[test]
    fn fase15c_pares_invalidos_con_gunpowder() {
        // Wiki Brewing: solo las POCIONES se combinan con pólvora.
        // INVÁLIDO (documentado en ROADMAP 15C §2):
        assert!(
            brew_output(items::WATER_BOTTLE, items::GUNPOWDER).is_none(),
            "el agua no se lanza (wiki: solo pociones)"
        );
        // Splash + pólvora: terminal (no hay splash de splash).
        assert!(
            brew_output(items::SPLASH_POISON, items::GUNPOWDER).is_none(),
            "splash + pólvora no existe"
        );
        assert!(
            brew_output(items::SPLASH_SWIFTNESS_II, items::GUNPOWDER).is_none()
        );
        // Glass Bottle + pólvora: sin receta.
        assert!(
            brew_output(items::GLASS_BOTTLE, items::GUNPOWDER).is_none()
        );
        // Las splash NO son bebibles (se lanzan; wiki Splash Potion).
        assert!(!is_drinkable(items::SPLASH_AWKWARD));
        assert!(!is_drinkable(items::SPLASH_STRENGTH_II));
    }

    #[test]
    fn fase15c_splash_info_duraciones_identicas() {
        // Wiki Brewing: "Gunpowder affects the application of the
        // potion when used (thrown vs. being consumed)" — las
        // duraciones son IDÉNTICAS a la bebible.
        let pairs = [
            (items::POTION_SWIFTNESS, items::SPLASH_SWIFTNESS),
            (items::POTION_SWIFTNESS_EXT, items::SPLASH_SWIFTNESS_EXT),
            (items::POTION_SWIFTNESS_II, items::SPLASH_SWIFTNESS_II),
            (items::POTION_POISON, items::SPLASH_POISON),
            (items::POTION_POISON_EXT, items::SPLASH_POISON_EXT),
            (items::POTION_POISON_II, items::SPLASH_POISON_II),
            (items::POTION_REGEN, items::SPLASH_REGEN),
            (items::POTION_REGEN_EXT, items::SPLASH_REGEN_EXT),
            (items::POTION_REGEN_II, items::SPLASH_REGEN_II),
            (items::POTION_STRENGTH, items::SPLASH_STRENGTH),
            (items::POTION_STRENGTH_EXT, items::SPLASH_STRENGTH_EXT),
            (items::POTION_STRENGTH_II, items::SPLASH_STRENGTH_II),
        ];
        for (bebible, splash) in pairs {
            assert_eq!(
                splash_info(splash),
                potion_info(bebible),
                "splash {} debe heredar la info de {}",
                splash,
                bebible
            );
        }
        // Awkward/Mundane/Thick: sin efecto (None).
        assert_eq!(splash_info(items::SPLASH_AWKWARD), None);
        assert_eq!(splash_info(items::SPLASH_MUNDANE), None);
        assert_eq!(splash_info(items::SPLASH_THICK), None);
        // Splash_source: las 15 mapean a su familia bebible.
        assert_eq!(splash_source(items::SPLASH_AWKWARD), Some(items::POTION_AWKWARD));
        assert_eq!(splash_source(items::SPLASH_THICK), Some(items::POTION_THICK));
        assert_eq!(
            splash_source(items::SPLASH_STRENGTH_II),
            Some(items::POTION_STRENGTH_II)
        );
        assert_eq!(splash_source(items::WATER_BOTTLE), None);
        assert_eq!(splash_source(items::GLASS_BOTTLE), None);
        assert_eq!(splash_source(items::SUGAR), None);
    }

    #[test]
    fn fase15c_splash_color_cubre_las_15() {
        // Los 15 colores del líquido (render del proyectil); el
        // fallback de cristal NO debe aparecer en ninguna splash.
        let fallback = [198u8, 216u8, 234u8];
        for &item in items::SPLASH_ITEMS.iter() {
            let c = splash_color(item);
            assert_ne!(c, fallback, "splash {} cae al fallback", item);
        }
        // Casos concretos (mismos que los iconos).
        assert_eq!(splash_color(items::SPLASH_POISON), [86, 182, 62]);
        assert_eq!(splash_color(items::SPLASH_REGEN_II), [238, 62, 178]);
        assert_eq!(splash_color(items::SPLASH_MUNDANE), [128, 128, 128]);
    }

    #[test]
    fn fase15c_is_empty() {
        let mut eff = PotionEffects::default();
        assert!(eff.is_empty());
        eff.apply(Effect::Poison, 1, 100);
        assert!(!eff.is_empty());
        eff.clear();
        assert!(eff.is_empty());
    }

    // -- Fase 16C (wiki Brewing_2011: Potion of Healing "Restores
    // {{healthbar|6}} per potion. Instant") ---------------------------

    #[test]
    fn fase16c_recetas_de_curacion() {
        // Glistering Melon + Water Bottle → Mundane (regla
        // base-secundaria de 15B, como Spider Eye/Blaze Powder).
        assert_eq!(
            brew_output(items::WATER_BOTTLE, items::GLISTERING_MELON),
            Some(items::POTION_MUNDANE)
        );
        // Glistering Melon + Awkward → Potion of Healing (wiki
        // Melon_Slice_2011: "brewed with Awkward → Instant Health").
        assert_eq!(
            brew_output(items::POTION_AWKWARD, items::GLISTERING_MELON),
            Some(items::POTION_HEALING)
        );
        // + pólvora → splash (wiki Brewing 2011).
        assert_eq!(
            brew_output(items::POTION_HEALING, items::GUNPOWDER),
            Some(items::SPLASH_HEALING)
        );
        // La curación NO se puede mejorar (sin terciarias en 1.0).
        assert_eq!(brew_output(items::POTION_HEALING, items::REDSTONE), None);
        assert_eq!(brew_output(items::POTION_HEALING, items::GLOWSTONE_DUST), None);
    }

    #[test]
    fn fase16c_curacion_instantanea() {
        // "Restores healthbar|6 per potion" (calibrado con Bow_2011:
        // healthbar|N = N HP) → 6 HP instantáneos.
        assert_eq!(HEAL_HP, 6);
        assert_eq!(instant_heal(items::POTION_HEALING), Some(6));
        assert_eq!(instant_heal(items::POTION_SWIFTNESS), None);
        assert_eq!(instant_heal(items::WATER_BOTTLE), None);
        // BEBIBLE (aunque su efecto no sea un `Effect` de duración).
        assert!(is_drinkable(items::POTION_HEALING));
        assert!(!is_drinkable(items::SPLASH_HEALING), "la splash se lanza");
        // La splash cura plano (sin falloff — documentado).
        assert_eq!(splash_instant_heal(items::SPLASH_HEALING), Some(6));
        assert_eq!(splash_instant_heal(items::SPLASH_POISON), None);
        // Sin efecto DE DURACIÓN (el enum Effect es de duración).
        assert_eq!(potion_info(items::POTION_HEALING), None);
        assert_eq!(splash_info(items::SPLASH_HEALING), None);
        // drink() no aplica efecto de duración (el heal lo aplica el
        // llamador con instant_heal).
        let mut eff = PotionEffects::default();
        assert!(!eff.drink(items::POTION_HEALING));
        assert!(eff.is_empty());
    }

    #[test]
    fn fase16c_splash_color_curacion() {
        assert_eq!(splash_color(items::SPLASH_HEALING), [226, 84, 84]);
        assert_eq!(
            splash_source(items::SPLASH_HEALING),
            Some(items::POTION_HEALING)
        );
    }
    // -- Mejora 2: pociones que faltan en 1.0 --------------------------

    #[test]
    fn mejora2_recetas_duraciones_y_dano_instantaneo() {
        // Duraciones exactas de la wiki (timed potions).
        assert_eq!(potion_info(items::POTION_FIRE_RESISTANCE), Some((Effect::FireResistance, 1, 3 * MIN)));
        assert_eq!(potion_info(items::POTION_FIRE_RESISTANCE_EXT), Some((Effect::FireResistance, 1, 8 * MIN)));
        assert_eq!(potion_info(items::POTION_WEAKNESS), Some((Effect::Weakness, 1, 90 * TICKS_PER_SEC)));
        assert_eq!(potion_info(items::POTION_WEAKNESS_EXT), Some((Effect::Weakness, 1, 4 * MIN)));
        assert_eq!(potion_info(items::POTION_SLOWNESS), Some((Effect::Slowness, 1, 90 * TICKS_PER_SEC)));
        assert_eq!(potion_info(items::POTION_SLOWNESS_EXT), Some((Effect::Slowness, 1, 4 * MIN)));
        // Harming es instantánea (no es Effect de duración), pero bebible.
        assert_eq!(potion_info(items::POTION_HARMING), None);
        assert_eq!(potion_info(items::POTION_HARMING_II), None);
        assert!(is_drinkable(items::POTION_HARMING));
        assert!(is_drinkable(items::POTION_HARMING_II));
        assert_eq!(instant_damage(items::POTION_HARMING), Some(6));
        assert_eq!(instant_damage(items::POTION_HARMING_II), Some(12));
        assert_eq!(instant_damage(items::POTION_HEALING), None);
        assert_eq!(splash_instant_damage(items::SPLASH_HARMING), Some(6));
        assert_eq!(splash_instant_damage(items::SPLASH_HARMING_II), Some(12));
        assert_eq!(splash_instant_damage(items::SPLASH_POISON), None);

        // Árbol de brewing (reactivos nuevos y corrupciones).
        assert_eq!(brew_output(items::WATER_BOTTLE, items::MAGMA_CREAM), Some(items::POTION_MUNDANE));
        assert_eq!(brew_output(items::WATER_BOTTLE, items::FERMENTED_SPIDER_EYE), Some(items::POTION_WEAKNESS));
        assert_eq!(brew_output(items::POTION_AWKWARD, items::MAGMA_CREAM), Some(items::POTION_FIRE_RESISTANCE));
        assert_eq!(brew_output(items::POTION_SWIFTNESS, items::FERMENTED_SPIDER_EYE), Some(items::POTION_SLOWNESS));
        assert_eq!(brew_output(items::POTION_SWIFTNESS_EXT, items::FERMENTED_SPIDER_EYE), Some(items::POTION_SLOWNESS_EXT));
        assert_eq!(brew_output(items::POTION_HEALING, items::FERMENTED_SPIDER_EYE), Some(items::POTION_HARMING));
        assert_eq!(brew_output(items::POTION_POISON, items::FERMENTED_SPIDER_EYE), Some(items::POTION_HARMING));
        assert_eq!(brew_output(items::POTION_HARMING, items::GLOWSTONE_DUST), Some(items::POTION_HARMING_II));
        assert_eq!(brew_output(items::POTION_FIRE_RESISTANCE, items::REDSTONE), Some(items::POTION_FIRE_RESISTANCE_EXT));
        assert_eq!(brew_output(items::POTION_WEAKNESS, items::REDSTONE), Some(items::POTION_WEAKNESS_EXT));
        assert_eq!(brew_output(items::POTION_SLOWNESS, items::REDSTONE), Some(items::POTION_SLOWNESS_EXT));
        // Splash con pólvora para las 8 nuevas.
        for (potion, splash) in [
            (items::POTION_FIRE_RESISTANCE, items::SPLASH_FIRE_RESISTANCE),
            (items::POTION_FIRE_RESISTANCE_EXT, items::SPLASH_FIRE_RESISTANCE_EXT),
            (items::POTION_WEAKNESS, items::SPLASH_WEAKNESS),
            (items::POTION_WEAKNESS_EXT, items::SPLASH_WEAKNESS_EXT),
            (items::POTION_SLOWNESS, items::SPLASH_SLOWNESS),
            (items::POTION_SLOWNESS_EXT, items::SPLASH_SLOWNESS_EXT),
            (items::POTION_HARMING, items::SPLASH_HARMING),
            (items::POTION_HARMING_II, items::SPLASH_HARMING_II),
        ] {
            assert_eq!(brew_output(potion, items::GUNPOWDER), Some(splash));
            assert_eq!(splash_source(splash), Some(potion));
        }
        assert_eq!(splash_info(items::SPLASH_FIRE_RESISTANCE), Some((Effect::FireResistance, 1, 3 * MIN)));
        assert_eq!(splash_info(items::SPLASH_SLOWNESS_EXT), Some((Effect::Slowness, 1, 4 * MIN)));
        assert_eq!(splash_info(items::SPLASH_HARMING), None);
        // Pares inválidos.
        assert_eq!(brew_output(items::POTION_AWKWARD, items::FERMENTED_SPIDER_EYE), None);
        assert_eq!(brew_output(items::POTION_WEAKNESS, items::GLOWSTONE_DUST), None);
        assert_eq!(brew_output(items::POTION_FIRE_RESISTANCE, items::GLOWSTONE_DUST), None);
        assert_eq!(brew_output(items::POTION_SLOWNESS, items::GLOWSTONE_DUST), None);
    }

    #[test]
    fn mejora2_efectos_nuevos_tick_speed_weakness_y_pack_extra() {
        let mut eff = PotionEffects::default();
        assert!(eff.drink(items::POTION_FIRE_RESISTANCE));
        assert_eq!(eff.fire_resistance, Some((1, 3 * MIN)));
        assert!(eff.fire_resistant());
        assert!(eff.drink(items::POTION_SLOWNESS));
        assert_eq!(eff.slowness, Some((1, 90 * TICKS_PER_SEC)));
        assert!((eff.speed_mult() - 0.85).abs() < 1e-5, "Slowness I ×0.85");
        // Strength y Weakness se combinan en melee_bonus.
        eff.apply(Effect::Strength, 1, 1000);
        eff.apply(Effect::Weakness, 1, 90 * TICKS_PER_SEC);
        assert_eq!(eff.strength_bonus(), 3);
        assert_eq!(eff.weakness_penalty(), 4);
        assert_eq!(eff.melee_bonus(), -1);
        eff.apply(Effect::Strength, 2, 1000);
        assert_eq!(eff.melee_bonus(), 2);
        // Velocidad con Swiftness II + Slowness I = 1.4 × 0.85.
        eff.apply(Effect::Swiftness, 2, 1000);
        assert!((eff.speed_mult() - 1.4 * 0.85).abs() < 1e-5);
        // describe añade los nuevos activos (y conserva el formato viejo).
        let d = eff.describe();
        assert!(d.contains("fireres=180s(lvl1)"), "describe={d}");
        assert!(d.contains("weakness=90s(lvl1)"), "describe={d}");
        assert!(d.contains("slowness=90s(lvl1)"), "describe={d}");
        // pack_extra / unpack_extra (15 B) conserva los 3 nuevos.
        let extra = eff.pack_extra();
        assert_eq!(extra.len(), 15);
        let mut restored = PotionEffects::default();
        restored.unpack_extra(extra);
        assert_eq!(restored.fire_resistance, Some((1, 3 * MIN)));
        assert_eq!(restored.weakness, Some((1, 90 * TICKS_PER_SEC)));
        assert_eq!(restored.slowness, Some((1, 90 * TICKS_PER_SEC)));
        assert!(restored.has_extra());
        // El pack base de 20 B sigue sin incluirlos (layout v16 intacto).
        let base = PotionEffects::unpack(eff.pack());
        assert!(base.fire_resistance.is_none() && base.weakness.is_none() && base.slowness.is_none());
        // tick decrementa y caduca los tres.
        let mut e2 = PotionEffects::default();
        e2.apply(Effect::Slowness, 1, 2);
        e2.apply(Effect::Weakness, 1, 2);
        e2.apply(Effect::FireResistance, 1, 2);
        e2.tick();
        assert!(e2.slowness.is_some() && e2.weakness.is_some() && e2.fire_resistance.is_some());
        e2.tick();
        assert!(e2.slowness.is_none() && e2.weakness.is_none() && e2.fire_resistance.is_none());
        assert!(!e2.has_extra() && e2.is_empty());
    }

}
