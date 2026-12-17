//! Encantamientos (Fase 15A del roadmap).
//!
//! Wiki congelada (revisiones ≤ 2011-11-20 = estado en Minecraft 1.0):
//! [Enchanting](https://minecraft.wiki/w/Enchanting) rev 207876
//! (2011-11-19). Todo este módulo replica el algoritmo de 1.0:
//!
//! - **Tipos** (EIDs de la wiki): ARMA (Sharpness, Smite, Bane of
//!   Arthropods, Knockback, Fire Aspect, Looting), HERRAMIENTA
//!   (Efficiency, Silk Touch, Unbreaking, Fortune) y, desde la mejora 2,
//!   las 7 de ARMADURA (Protection, Fire Protection, Feather Falling,
//!   Blast Protection, Projectile Protection, Respiration, Aqua
//!   Affinity). Indexadas 0..16 en [`NAMES`].
//! - **Categorías** (wiki, columna "Enchantable item"): la espada
//!   recibe las de arma; pico/hacha/pala, las de herramienta; las
//!   piezas de armadura, las de armadura (Protección y las cuatro
//!   protecciones elementales en todas; Feather Falling sólo botas;
//!   Respiration y Aqua Affinity sólo yelmo). No hay arco → Power fuera
//!   de alcance.
//! - **Algoritmo** (wiki "How Enchantments Are Chosen", 3 pasos):
//!   1. Nivel base por slot = (rand 1..5 + rand 1..⌊b/2⌋ + rand 1..b)
//!      × factor de slot (0.50/0.66/1.00), b = estanterías (tope 30);
//!      si b=0 los términos 2 y 3 son 0. Modificador 1: +
//!      triangular(0..enchantability) + 1. Modificador 2: ×
//!      uniform(0.75, 1.25), redondeo al entero más cercano → L.
//!   2. Poder por tipo: el MAYOR poder cuyo rango [min, max] de la
//!      tabla "Modified Enchantment level" contiene L (solapamientos →
//!      poder mayor). Si ningún tipo casa, el slot queda vacío SIN
//!      coste ("the item is left un-enchanted, but you are not
//!      charged").
//!   3. Selección por PESO (tabla wiki); bonificaciones con prob
//!      (L+1)/50 desde la lista precalculada del slot respetando
//!      conflictos (tope 3 — decisión documentada en ROADMAP 15A).
//! - **Coste** = L ("Enchantment level is the cost of the enchantment
//!   in experience levels", wiki).
//! - **Conflictos** (wiki "Conflicting Enchantments"): todo encantamiento
//!   conflict with itself; Sharpness/Smite/Bane of Arthropods conflictan
//!   entre sí.
//! - **Nombres alienígenas**: 3-5 palabras de la lista de la wiki
//!   (marcada "DO NOT DELETE"), concatenadas; SOLO display (wiki: "the
//!   names are not actually saved with the item"). La fuente SGA es un
//!   asset de Mojang: se muestra en la fuente normal (documentado).
//!
//! `Slot.ench` empaqueta los 17 tipos en un u64: 3 bits por tipo
//! (nivel 0-5; 51 bits usados). El guardado v23 conserva los 32 bits
//! bajos en el cuerpo v22 y los altos en su extensión opcional. Los
//! efectos de cada encantamiento en el gameplay viven en
//! main.rs/mobs.rs/items.rs/player.rs (mejora 2).

use crate::items::{self, Material, ToolKind};
use crate::mobs::Rng;

/// Número de tipos de encantamiento del clon: 10 de arma/herramienta +
/// 7 de armadura (mejora 2).
pub const ENCH_COUNT: usize = 17;

// Índices de tipo (orden del ROADMAP 15A §5).
pub const SHARPNESS: usize = 0;
pub const SMITE: usize = 1;
pub const BANE_OF_ARTHROPODS: usize = 2;
pub const KNOCKBACK: usize = 3;
pub const FIRE_ASPECT: usize = 4;
pub const LOOTING: usize = 5;
pub const EFFICIENCY: usize = 6;
pub const SILK_TOUCH: usize = 7;
pub const UNBREAKING: usize = 8;
pub const FORTUNE: usize = 9;
// Mejora 2: encantamientos de armadura (EIDs 0-6 de la wiki).
pub const PROTECTION: usize = 10;
pub const FIRE_PROTECTION: usize = 11;
pub const FEATHER_FALLING: usize = 12;
pub const BLAST_PROTECTION: usize = 13;
pub const PROJECTILE_PROTECTION: usize = 14;
pub const RESPIRATION: usize = 15;
pub const AQUA_AFFINITY: usize = 16;

/// Nombres originales (wiki Enchanting, tabla de encantamientos).
pub const NAMES: [&str; ENCH_COUNT] = [
    "Sharpness",
    "Smite",
    "Bane of Arthropods",
    "Knockback",
    "Fire Aspect",
    "Looting",
    "Efficiency",
    "Silk Touch",
    "Unbreaking",
    "Fortune",
    "Protection",
    "Fire Protection",
    "Feather Falling",
    "Blast Protection",
    "Projectile Protection",
    "Respiration",
    "Aqua Affinity",
];

/// Poder máximo de cada tipo (wiki: columna "Max. Enchantment power").
/// Silk Touch figura con máximo IV en la columna de la wiki pero su
/// tabla de niveles solo define el poder I (rango 25-75): se implementa
/// I (decisión documentada en ROADMAP 15A). Armadura: Protection/Fire/
/// Feather/Blast/Projectile IV; Respiration III; Aqua Affinity I.
pub const MAX_LEVEL: [u8; ENCH_COUNT] = [
    5, 5, 5, 2, 2, 3, 5, 1, 3, 3, 4, 4, 4, 4, 4, 3, 1,
];

/// Pesos de selección (wiki "Step Three", tabla de weights).
pub const WEIGHTS: [i32; ENCH_COUNT] = [
    10, 5, 5, 5, 2, 2, 10, 1, 5, 2, 10, 5, 5, 2, 5, 2, 2,
];

/// Rangos [min, max] del nivel modificado por poder (wiki tabla
/// "Modified Enchantment level"). `RANGES[kind][power-1]`; None = ese
/// poder no existe para el tipo.
///
/// Armas: Sharpness 1-21/17-37/33-53/49-69/65-85; Smite y Bane
/// 5-25/13-33/21-41/29-49/37-57; Knockback 5-55/25-75; Fire Aspect
/// 10-60/30-80; Looting 20-70/32-82/44-94.
/// Herramientas: Efficiency 1-51/16-66/33-81/46-96/61-111; Silk Touch
/// 25-75; Unbreaking 5-55/15-65/25-75; Fortune 20-70/32-82/44-94.
pub const RANGES: [[Option<(i32, i32)>; 5]; ENCH_COUNT] = [
    // Sharpness
    [
        Some((1, 21)),
        Some((17, 37)),
        Some((33, 53)),
        Some((49, 69)),
        Some((65, 85)),
    ],
    // Smite
    [
        Some((5, 25)),
        Some((13, 33)),
        Some((21, 41)),
        Some((29, 49)),
        Some((37, 57)),
    ],
    // Bane of Arthropods
    [
        Some((5, 25)),
        Some((13, 33)),
        Some((21, 41)),
        Some((29, 49)),
        Some((37, 57)),
    ],
    // Knockback
    [Some((5, 55)), Some((25, 75)), None, None, None],
    // Fire Aspect
    [Some((10, 60)), Some((30, 80)), None, None, None],
    // Looting
    [
        Some((20, 70)),
        Some((32, 82)),
        Some((44, 94)),
        None,
        None,
    ],
    // Efficiency
    [
        Some((1, 51)),
        Some((16, 66)),
        Some((33, 81)),
        Some((46, 96)),
        Some((61, 111)),
    ],
    // Silk Touch
    [Some((25, 75)), None, None, None, None],
    // Unbreaking
    [
        Some((5, 55)),
        Some((15, 65)),
        Some((25, 75)),
        None,
        None,
    ],
    // Fortune
    [
        Some((20, 70)),
        Some((32, 82)),
        Some((44, 94)),
        None,
        None,
    ],
    // Protection (mejora 2; wiki tabla de armadura)
    [
        Some((1, 12)),
        Some((12, 23)),
        Some((23, 34)),
        Some((34, 45)),
        None,
    ],
    // Fire Protection
    [
        Some((10, 18)),
        Some((18, 26)),
        Some((26, 34)),
        Some((34, 42)),
        None,
    ],
    // Feather Falling
    [
        Some((5, 12)),
        Some((11, 18)),
        Some((17, 24)),
        Some((23, 30)),
        None,
    ],
    // Blast Protection
    [
        Some((5, 13)),
        Some((13, 21)),
        Some((21, 29)),
        Some((29, 37)),
        None,
    ],
    // Projectile Protection
    [
        Some((3, 9)),
        Some((9, 15)),
        Some((15, 21)),
        Some((21, 27)),
        None,
    ],
    // Respiration
    [
        Some((10, 40)),
        Some((20, 50)),
        Some((30, 60)),
        None,
        None,
    ],
    // Aqua Affinity
    [Some((1, 41)), None, None, None, None],
];

/// Encantaciones de daño mutuamente excluyentes (wiki: "All damage
/// enchantments (Sharpness, Smite, and Bane of Arthropods) conflict
/// with each other").
pub const DAMAGE_KINDS: [usize; 3] = [SHARPNESS, SMITE, BANE_OF_ARTHROPODS];

/// ¿Es un encantamiento de daño (excluyentes entre sí)?
pub fn is_damage_kind(kind: usize) -> bool {
    matches!(kind, SHARPNESS | SMITE | BANE_OF_ARTHROPODS)
}

/// Protecciones de armadura excluyentes entre sí (wiki: Protection
/// conflictúa con Fire/Blast/Projectile Protection; las tres últimas
/// también entre sí).
pub const PROTECTION_KINDS: [usize; 4] = [
    PROTECTION,
    FIRE_PROTECTION,
    BLAST_PROTECTION,
    PROJECTILE_PROTECTION,
];

/// ¿Es una de las cuatro protecciones excluyentes?
pub fn is_protection_kind(kind: usize) -> bool {
    PROTECTION_KINDS.contains(&kind)
}

/// Categoría de encantamiento de un ítem (wiki "Enchantable item"):
/// espada → armas; pico/hacha/pala → herramientas; armadura → sus
/// encantamientos de armadura (por pieza); cualquier otro → None.
pub fn category_of(item: u16) -> Option<&'static [usize]> {
    const WEAPON: &[usize] = &[
        SHARPNESS,
        SMITE,
        BANE_OF_ARTHROPODS,
        KNOCKBACK,
        FIRE_ASPECT,
        LOOTING,
    ];
    const TOOL: &[usize] = &[EFFICIENCY, SILK_TOUCH, UNBREAKING, FORTUNE];
    const ARMOR_BODY: &[usize] = &[
        PROTECTION,
        FIRE_PROTECTION,
        BLAST_PROTECTION,
        PROJECTILE_PROTECTION,
    ];
    const ARMOR_HEAD: &[usize] = &[
        PROTECTION,
        FIRE_PROTECTION,
        BLAST_PROTECTION,
        PROJECTILE_PROTECTION,
        RESPIRATION,
        AQUA_AFFINITY,
    ];
    const ARMOR_FEET: &[usize] = &[
        PROTECTION,
        FIRE_PROTECTION,
        FEATHER_FALLING,
        BLAST_PROTECTION,
        PROJECTILE_PROTECTION,
    ];
    if let Some((piece, _)) = items::armor_info(item) {
        return Some(match piece {
            0 => ARMOR_HEAD,  // yelmo/cap
            3 => ARMOR_FEET,  // botas
            _ => ARMOR_BODY,  // pechera/tunic, pildoras/pants
        });
    }
    let t = items::tool_of(item)?;
    match t.kind {
        ToolKind::Sword => Some(WEAPON),
        ToolKind::Pickaxe | ToolKind::Axe | ToolKind::Shovel => Some(TOOL),
    }
}

/// ¿El ítem es encantable (wiki "Enchantable Items")?
pub fn enchantable(item: u16) -> bool {
    category_of(item).is_some()
}

// ---------------------------------------------------------------------------
// Empaquetado en Slot.ench (u64: 3 bits por tipo, nivel 0-5)
// ---------------------------------------------------------------------------

/// Nivel del tipo `kind` empaquetado en `ench` (0 = ausente).
#[inline]
pub fn get(ench: u64, kind: usize) -> u8 {
    ((ench >> (kind * 3)) & 7) as u8
}

/// Devuelve `ench` con el nivel del tipo `kind` puesto en `level`
/// (0 borra el tipo).
#[inline]
pub fn set(ench: u64, kind: usize, level: u8) -> u64 {
    let shift = (kind * 3) as u32;
    (ench & !(7u64 << shift)) | ((level as u64 & 7) << shift)
}

/// ¿El ítem ya tiene el tipo `kind`?
#[inline]
pub fn has(ench: u64, kind: usize) -> bool {
    get(ench, kind) > 0
}

/// Añade (kind, level) al paquete; devuelve el nuevo paquete.
#[inline]
pub fn add(ench: u64, kind: usize, level: u8) -> u64 {
    set(ench, kind, level)
}

/// Lista "Sharpness IV, Unbreaking II" para la IA / debug.
pub fn describe(ench: u64) -> Vec<String> {
    let mut out = Vec::new();
    for kind in 0..ENCH_COUNT {
        let lvl = get(ench, kind);
        if lvl > 0 {
            out.push(format!("{} {}", NAMES[kind], roman(lvl as u32)));
        }
    }
    out
}

/// Numeral romano 1-5 (display de poderes).
pub fn roman(n: u32) -> &'static str {
    match n {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        _ => "?",
    }
}

/// Encantabilidad de espada/herramienta por material (wiki tabla:
/// Wood 15, Stone 5, Iron 14, Diamond 10; el oro 22 no aplica — el
/// clon no tiene herramientas de oro, documentado en ROADMAP 15A).
pub fn enchantability(material: Material) -> i32 {
    match material {
        Material::Wood => 15,
        Material::Stone => 5,
        Material::Iron => 14,
        Material::Diamond => 10,
    }
}

// ---------------------------------------------------------------------------
// Nombres alienígenas (wiki: lista "DO NOT DELETE")
// ---------------------------------------------------------------------------

const WORDS: [&str; 55] = [
    "the", "elder", "scrolls", "klaatu", "berata", "niktu", "xyzzy", "bless", "curse", "light",
    "darkness", "fire", "air", "earth", "water", "hot", "dry", "cold", "wet", "ignite", "snuff",
    "embiggen", "twist", "shorten", "stretch", "fiddle", "destroy", "imbue", "galvanize",
    "enchant", "free", "limited", "range", "of", "towards", "inside", "sphere", "cube", "self",
    "other", "ball", "mental", "physical", "grow", "shrink", "demon", "elemental", "spirit",
    "animal", "creature", "beast", "humanoid", "undead", "fresh", "stale",
];

/// Nombre alienígena aleatorio: 3-5 palabras concatenadas (wiki:
/// "Three to five words are chosen from the list and appended to each
/// other"). Solo display.
pub fn alien_name(rng: &mut Rng) -> String {
    let n = 3 + rng.range(0, 3) as usize; // 3..=5
    let mut s = String::new();
    for _ in 0..n {
        s.push_str(WORDS[rng.range(0, WORDS.len() as i32) as usize]);
    }
    s
}

// ---------------------------------------------------------------------------
// Algoritmo de generación (wiki "How Enchantments Are Chosen")
// ---------------------------------------------------------------------------

/// Factores de slot (wiki: 0.50 top, 0.66 middle, 1.00 bottom).
const SLOT_FACTORS: [f32; 3] = [0.50, 0.66, 1.00];

/// Tope de estanterías contadas (wiki: "0 ≤ number of bookshelves ≤ 30").
pub const MAX_BOOKSHELVES: u8 = 30;

/// Paso 1 — nivel base de un slot (wiki fórmula de la intro):
/// (rand 1..5 + rand 1..⌊b/2⌋ + rand 1..b) × factor; si b=0 los
/// términos 2 y 3 son 0.
fn base_level(slot: usize, b: u8, rng: &mut Rng) -> f32 {
    let t1 = rng.range(1, 6); // 1..=5
    let half = (b / 2) as i32;
    let t2 = if b >= 2 { rng.range(1, half + 1) } else { 0 };
    let t3 = if b >= 1 { rng.range(1, b as i32 + 1) } else { 0 };
    ((t1 + t2 + t3) as f32) * SLOT_FACTORS[slot]
}

/// Paso 1 completo — nivel modificado L de un slot:
/// (base + tri(0..ench) + 1) × uniform(0.75, 1.25), redondeo al entero
/// más cercano. El triangular (wiki: "picks a number between 0 and the
/// enchantability (with enchantability / 2 the most probable result)")
/// se aproxima como la media de dos uniformes × ench.
/// (base + tri(0..ench) + 1) × uniform(0.75, 1.25), redondeo.
pub fn modified_level(slot: usize, b: u8, ench: i32, rng: &mut Rng) -> i32 {
    let base = base_level(slot, b, rng);
    let u1 = rng.f01();
    let u2 = rng.f01();
    let tri = ((u1 + u2) * 0.5 * ench as f32).round();
    let tri = tri.clamp(0.0, ench as f32);
    let mult = 0.75 + rng.f01() * 0.5;
    (((base + tri + 1.0) * mult).round()) as i32
}

/// Paso 2 — lista de (tipo, poder) posibles para una categoría y un
/// nivel modificado, excluyendo tipos ya presentes en el ítem y los de
/// daño excluyentes ya presentes (wiki "Conflicting Enchantments").
pub fn possible_list(category: &[usize], level: i32, on_item: u64) -> Vec<(usize, u8)> {
    let mut out = Vec::new();
    let damage_present = DAMAGE_KINDS.iter().any(|k| has(on_item, *k));
    let protection_present = PROTECTION_KINDS.iter().any(|k| has(on_item, *k));
    for &kind in category {
        if has(on_item, kind) {
            continue; // "Every enchantment conflicts with itself"
        }
        if is_damage_kind(kind) && damage_present {
            continue; // los de daño conflictan entre sí
        }
        if is_protection_kind(kind) && protection_present {
            continue; // las cuatro protecciones conflictan entre sí
        }
        // Poder = el MAYOR cuyo rango contiene el nivel.
        let mut power = 0u8;
        for p in 1..=MAX_LEVEL[kind] {
            if let Some((lo, hi)) = RANGES[kind][(p - 1) as usize] {
                if level >= lo && level <= hi {
                    power = p as u8;
                }
            }
        }
        if power > 0 {
            out.push((kind, power));
        }
    }
    out
}

/// Selección por peso (wiki "Step Three"): índice dentro de la lista.
fn pick_weighted(list: &[(usize, u8)], rng: &mut Rng) -> Option<usize> {
    if list.is_empty() {
        return None;
    }
    let total: i32 = list.iter().map(|(k, _)| WEIGHTS[*k]).sum();
    let mut roll = rng.range(0, total);
    for (i, (k, _)) in list.iter().enumerate() {
        roll -= WEIGHTS[*k];
        if roll < 0 {
            return Some(i);
        }
    }
    Some(list.len() - 1)
}

/// Una opción del menu de la mesa (wiki: el jugador solo conoce el
/// NIVEL — "The only thing you can know for sure about them is their
/// level"; el nombre alienígena es decorativo).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnchantOption {
    /// Tipo de encantamiento.
    pub kind: usize,
    /// Poder (1..=MAX_LEVEL[kind]).
    pub power: u8,
    /// Coste en niveles de experiencia (= L, el nivel modificado).
    pub cost: i32,
    /// Nombre alienígena de display (NO se guarda en el ítem).
    pub alien: String,
}

/// Tope de bonificaciones por elección (decisión documentada ROADMAP
/// 15A — el bucle de la wiki no lo acota).
const MAX_BONUS: usize = 3;

/// Genera las 3 opciones de la mesa para un ítem (wiki: los niveles se
/// generan POR SLOT con la fórmula de la intro). `on_item` = paquete
/// de encantamientos ya presentes; `bookshelves` = estanterías válidas
/// (tope 30). Un slot sin tipos posibles queda None (sin coste).
pub fn generate_options(
    item: u16,
    on_item: u64,
    bookshelves: u8,
    rng: &mut Rng,
) -> [Option<EnchantOption>; 3] {
    let Some(category) = category_of(item) else {
        return [None, None, None];
    };
    let b = bookshelves.min(MAX_BOOKSHELVES);
    let ench = match items::tool_of(item) {
        Some(t) => enchantability(t.material),
        None => 0,
    };
    let mut opts = [None, None, None];
    for slot in 0..3 {
        let level = modified_level(slot, b, ench, rng);
        let list = possible_list(category, level, on_item);
        if let Some(i) = pick_weighted(&list, rng) {
            let (kind, power) = list[i];
            opts[slot] = Some(EnchantOption {
                kind,
                power,
                cost: level,
                alien: alien_name(rng),
            });
        }
    }
    opts
}

/// Bucle de bonificaciones (wiki "Step Three" tras la primera
/// elección): con prob (L+1)/50 se añade otra encantación de la lista
/// precalculada del slot, respetando conflictos (los ya presentes en
/// el ítem + las ya elegidas en esta elección). Devuelve las
/// bonificaciones elegidas (tipo, poder).
pub fn bonus_enchants(
    slot_list: &[(usize, u8)],
    on_item: u64,
    chosen: &mut Vec<usize>,
    level: i32,
    rng: &mut Rng,
) -> Vec<(usize, u8)> {
    let mut out = Vec::new();
    while out.len() < MAX_BONUS {
        if rng.f01() >= (level + 1) as f32 / 50.0 {
            break;
        }
        let damage_present = DAMAGE_KINDS
            .iter()
            .any(|k| has(on_item, *k) || chosen.contains(k))
            || chosen.iter().any(|k| is_damage_kind(*k));
        let protection_present = PROTECTION_KINDS
            .iter()
            .any(|k| has(on_item, *k) || chosen.contains(k))
            || chosen.iter().any(|k| is_protection_kind(*k));
        let candidates: Vec<(usize, u8)> = slot_list
            .iter()
            .copied()
            .filter(|(k, _)| {
                !has(on_item, *k)
                    && !chosen.contains(k)
                    && !out.iter().any(|(k2, _)| k2 == k)
                    && !(is_damage_kind(*k) && damage_present)
                    && !(is_protection_kind(*k) && protection_present)
            })
            .collect();
        let Some(i) = pick_weighted(&candidates, rng) else {
            break;
        };
        chosen.push(candidates[i].0);
        out.push(candidates[i]);
    }
    out
}

/// Recalcula la lista posible de un slot dado su nivel (para las
/// bonificaciones al elegir — la wiki: "they were all pre-calculated
/// in Step Two").
pub fn slot_list(item: u16, on_item: u64, level: i32) -> Vec<(usize, u8)> {
    match category_of(item) {
        Some(cat) => possible_list(cat, level, on_item),
        None => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Estanterías (wiki Enchanting 2011, intro): "the bookshelf must have
// a line of sight to the table, (with the exception of the corners) be
// placed horizontally within 2 blocks of the enchantment table and
// must be either on the same level or level above the table".
// ---------------------------------------------------------------------------

/// Cuenta las estanterías válidas alrededor de una mesa
/// (`table` = (x, y, z) de la mesa). Interpretación CONGELADA en el
/// ROADMAP 15A §7:
/// - Chebyshev ≤ 2 horizontal y dy ∈ {0, 1} ("same level or level
///   above");
/// - LOS: la celda DELANTE de la estantería (hacia la mesa, por el eje
///   dominante —empate→x—, a la altura de la estantería) debe ser
///   transparente;
/// - las esquinas (|dx| = 2 ∧ |dz| = 2) quedan EXENTAS de LOS
///   ("with the exception of the corners" — interpretación
///   documentada);
/// - tope 30 ("the table stops counting the bookshelves at thirty").
pub fn count_bookshelves(world: &crate::world::World, table: (i32, i32, i32)) -> u8 {
    let (tx, ty, tz) = table;
    let mut count = 0u32;
    for dy in 0..=1i32 {
        for dx in -2..=2i32 {
            for dz in -2..=2i32 {
                if dx == 0 && dz == 0 {
                    continue; // la celda de la mesa misma.
                }
                let bx = tx + dx;
                let by = ty + dy;
                let bz = tz + dz;
                if world.get(bx, by, bz) != crate::blocks::BOOKSHELF {
                    continue;
                }
                if dx.abs() == 2 && dz.abs() == 2 {
                    count += 1; // esquina: exenta de LOS.
                    continue;
                }
                let (cx, cz) = if dx.abs() >= dz.abs() {
                    (bx - dx.signum(), bz)
                } else {
                    (bx, bz - dz.signum())
                };
                if !crate::blocks::is_opaque(world.get(cx, by, cz)) {
                    count += 1;
                }
            }
        }
    }
    count.min(MAX_BOOKSHELVES as u32) as u8
}

// ---------------------------------------------------------------------------
// Tests (wiki Enchanting rev 2011-11-19)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;

    fn rng(seed: u64) -> Rng {
        Rng::new(seed)
    }

    #[test]
    fn empaquetado_get_set_has() {
        let mut e = 0u64;
        e = add(e, SHARPNESS, 4);
        e = add(e, FORTUNE, 3);
        assert_eq!(get(e, SHARPNESS), 4);
        assert_eq!(get(e, FORTUNE), 3);
        assert_eq!(get(e, SMITE), 0);
        assert!(has(e, SHARPNESS) && has(e, FORTUNE));
        assert!(!has(e, KNOCKBACK));
        // Borrar un tipo no toca a los demás.
        let e2 = set(e, SHARPNESS, 0);
        assert_eq!(get(e2, SHARPNESS), 0);
        assert_eq!(get(e2, FORTUNE), 3);
        // 17 tipos × 3 bits = 51 bits ≤ 64: todos coexisten.
        let mut full = 0u64;
        for k in 0..ENCH_COUNT {
            full = add(full, k, 5);
        }
        for k in 0..ENCH_COUNT {
            assert_eq!(get(full, k), 5, "tipo {k}");
        }
    }

    #[test]
    fn categorias_wiki() {
        // Espada → armas; pico/hacha/pala → herramientas; resto → no.
        assert_eq!(
            category_of(items::IRON_SWORD),
            Some(&[SHARPNESS, SMITE, BANE_OF_ARTHROPODS, KNOCKBACK, FIRE_ASPECT, LOOTING][..])
        );
        assert_eq!(
            category_of(items::DIAMOND_PICKAXE),
            Some(&[EFFICIENCY, SILK_TOUCH, UNBREAKING, FORTUNE][..])
        );
        assert!(category_of(items::IRON_AXE).is_some());
        assert!(category_of(items::IRON_SHOVEL).is_some());
        assert!(category_of(crate::blocks::DIRT as u16).is_none());
        assert!(category_of(items::STRING).is_none());
        assert!(enchantable(items::WOODEN_SWORD));
        assert!(!enchantable(items::BREAD));
    }

    #[test]
    fn enchantabilidad_wiki() {
        assert_eq!(enchantability(Material::Wood), 15);
        assert_eq!(enchantability(Material::Stone), 5);
        assert_eq!(enchantability(Material::Iron), 14);
        assert_eq!(enchantability(Material::Diamond), 10);
    }

    #[test]
    fn rangos_wiki_muestreados() {
        // Sharpness I-V (wiki tabla de armas).
        assert_eq!(RANGES[SHARPNESS][0], Some((1, 21)));
        assert_eq!(RANGES[SHARPNESS][4], Some((65, 85)));
        // Knockback solo I-II; Fire Aspect solo I-II.
        assert_eq!(RANGES[KNOCKBACK][1], Some((25, 75)));
        assert_eq!(RANGES[KNOCKBACK][2], None);
        assert_eq!(RANGES[FIRE_ASPECT][1], Some((30, 80)));
        // Looting III y Fortune III comparten 44-94.
        assert_eq!(RANGES[LOOTING][2], Some((44, 94)));
        assert_eq!(RANGES[FORTUNE][2], Some((44, 94)));
        // Efficiency V: 61-111.
        assert_eq!(RANGES[EFFICIENCY][4], Some((61, 111)));
        // Silk Touch solo I: 25-75.
        assert_eq!(RANGES[SILK_TOUCH][0], Some((25, 75)));
        assert_eq!(RANGES[SILK_TOUCH][1], None);
    }

    #[test]
    fn lista_posible_nivel_40_espada() {
        // L=40 sin encantamientos previos (espada):
        // Sharpness III (33-53), Smite III (21-41), Knockback II
        // (25-75), Fire Aspect I (10-60), Looting I (20-70).
        let cat = category_of(items::IRON_SWORD).unwrap();
        let list = possible_list(cat, 40, 0);
        let kinds: Vec<usize> = list.iter().map(|(k, _)| *k).collect();
        assert!(kinds.contains(&SHARPNESS));
        assert!(kinds.contains(&SMITE));
        assert!(kinds.contains(&KNOCKBACK));
        assert!(kinds.contains(&FIRE_ASPECT));
        assert!(kinds.contains(&LOOTING));
        assert_eq!(list.iter().find(|(k, _)| *k == SHARPNESS).unwrap().1, 3);
        assert_eq!(list.iter().find(|(k, _)| *k == KNOCKBACK).unwrap().1, 2);
    }

    #[test]
    fn conflictos_wiki() {
        let cat = category_of(items::IRON_SWORD).unwrap();
        // Con Sharpness presente: Smite y Bane excluidos, Sharpness
        // tampoco (conflict with itself).
        let on = add(0, SHARPNESS, 2);
        let list = possible_list(cat, 40, on);
        let kinds: Vec<usize> = list.iter().map(|(k, _)| *k).collect();
        assert!(!kinds.contains(&SHARPNESS));
        assert!(!kinds.contains(&SMITE));
        assert!(!kinds.contains(&BANE_OF_ARTHROPODS));
        // Knockback/Looting siguen posibles.
        assert!(kinds.contains(&KNOCKBACK));
    }

    #[test]
    fn nivel_modificado_cotas_wiki() {
        // b=0: base ≤ 5×1.0 = 5; madera (ench 15): L ≤ (5+15+1)×1.25
        // ≈ 26. Diamond pickaxe (ench 10), b=30: base ≤ 50;
        // L ≤ (50+10+1)×1.25 ≈ 76.
        let mut r = rng(7);
        for _ in 0..2000 {
            let l0 = modified_level(2, 0, 15, &mut r);
            assert!((1..=27).contains(&l0), "b=0 madera L={l0}");
            let l1 = modified_level(2, 30, 10, &mut r);
            assert!((1..=77).contains(&l1), "b=30 diamante L={l1}");
        }
    }

    #[test]
    fn sharpness_v_alcanzable_con_30_estanterias() {
        // Con 30 estanterías y madera (ench 15), el pico de L es
        // (5+15+30+1)×1.25 ≈ 64… el rango V de Sharpness empieza en
        // 65: solo hierro/diamante con b=30 lo alcanzan. Verificar que
        // hierro (ench 14) SÍ puede reaching V y madera rara vez.
        let mut r = rng(11);
        let mut hierro_v = 0;
        for _ in 0..4000 {
            let l = modified_level(2, 30, 14, &mut r);
            if RANGES[SHARPNESS][4].unwrap().0 <= l {
                hierro_v += 1;
            }
        }
        assert!(hierro_v > 0, "hierro+b30 debe alcanzar Sharpness V");
    }

    #[test]
    fn generate_options_respetta_categorias_y_coste() {
        let mut r = rng(13);
        for iter in 0..300 {
            let opts = generate_options(items::DIAMOND_SWORD, 0, 15, &mut r);
            for o in opts.iter().flatten() {
                assert!(o.kind <= LOOTING, "espada solo armas");
                assert!(o.power >= 1 && o.power <= MAX_LEVEL[o.kind]);
                assert!(o.cost >= 1);
                // El coste casa con el rango del poder elegido.
                let (lo, hi) = RANGES[o.kind][(o.power - 1) as usize].unwrap();
                assert!(o.cost >= lo && o.cost <= hi, "iter {iter}");
                assert!(!o.alien.is_empty());
            }
        }
        // Herramienta → solo tipos de herramienta.
        let opts = generate_options(items::IRON_PICKAXE, 0, 30, &mut r);
        for o in opts.iter().flatten() {
            assert!(o.kind >= EFFICIENCY, "pico solo herramientas");
        }
        // Ítem no encantable → todo None.
        let opts = generate_options(items::BREAD, 0, 30, &mut r);
        assert!(opts.iter().all(|o| o.is_none()));
    }

    #[test]
    fn generate_options_determinista() {
        let mut a = rng(99);
        let mut b = rng(99);
        let oa = generate_options(items::IRON_SWORD, 0, 10, &mut a);
        let ob = generate_options(items::IRON_SWORD, 0, 10, &mut b);
        for (x, y) in oa.iter().zip(ob.iter()) {
            assert_eq!(x.is_none(), y.is_none());
            if let (Some(x), Some(y)) = (x, y) {
                assert_eq!(x.kind, y.kind);
                assert_eq!(x.power, y.power);
                assert_eq!(x.cost, y.cost);
                assert_eq!(x.alien, y.alien);
            }
        }
    }

    #[test]
    fn bane_of_arthropods_rangos_iguales_a_smite() {
        // La wiki da los mismos rangos a Smite y Bane.
        assert_eq!(RANGES[SMITE], RANGES[BANE_OF_ARTHROPODS]);
    }

    #[test]
    fn bonus_tope_3_y_sin_duplicados() {
        let list = vec![(SHARPNESS, 3), (KNOCKBACK, 2), (FIRE_ASPECT, 1), (LOOTING, 1)];
        let mut r = rng(21);
        for _ in 0..500 {
            let mut chosen = vec![SHARPNESS]; // espada ya con Sharpness
            let bonuses = bonus_enchants(&list, 0, &mut chosen, 80, &mut r);
            assert!(bonuses.len() <= MAX_BONUS);
            for (k, _) in &bonuses {
                assert_ne!(*k, SHARPNESS, "no duplicar el ya elegido");
                assert!(!is_damage_kind(*k) || *k != SMITE); // Sharpness elegido excluye Smite
            }
            // Sin duplicados entre bonificaciones.
            for i in 0..bonuses.len() {
                for j in i + 1..bonuses.len() {
                    assert_ne!(bonuses[i].0, bonuses[j].0);
                }
            }
        }
    }

    #[test]
    fn alien_name_3_a_5_palabras() {
        // La wiki concaten las palabras SIN espacios ("appended to each
        // other"); el test verifica la descomposición 3-5 palabras.
        let descomposes = |s: &str| -> Option<usize> {
            // DP: ¿se puede particionar en k palabras de la lista?
            let mut reach = vec![false; s.len() + 1];
            reach[0] = true;
            let mut count_at = vec![0usize; s.len() + 1];
            for i in 0..s.len() {
                if !reach[i] {
                    continue;
                }
                for w in WORDS.iter() {
                    if s[i..].starts_with(w) {
                        let j = i + w.len();
                        if !reach[j] || count_at[j] > count_at[i] + 1 {
                            reach[j] = true;
                            count_at[j] = count_at[i] + 1;
                        }
                    }
                }
            }
            if reach[s.len()] {
                Some(count_at[s.len()])
            } else {
                None
            }
        };
        let mut r = rng(31);
        for _ in 0..200 {
            let n = alien_name(&mut r);
            assert!(n.chars().all(|c| c.is_alphabetic()), "'{n}'");
            let k = descomposes(&n).unwrap_or_else(|| panic!("'{n}' no descompone"));
            assert!((3..=5).contains(&k), "'{n}' → {k} palabras");
        }
    }

    #[test]
    fn describe_roman_numerals() {
        let e = add(add(0, SHARPNESS, 4), UNBREAKING, 2);
        assert_eq!(describe(e), vec!["Sharpness IV", "Unbreaking II"]);
        assert_eq!(roman(5), "V");
    }

    #[test]
    fn estanterias_regla_congelada() {
        // Mundo de prueba con la mesa en el AIRE (y=40, sobre la
        // superficie ~23) para que solo cuenten las estanterías
        // colocadas a mano.
        let mut w = World::new(1337);
        let table = (96, 40, 96);
        w.set(96, 40, 96, crate::blocks::ENCHANTMENT_TABLE);
        // Sin estanterías: 0.
        assert_eq!(count_bookshelves(&w, table), 0);
        // Esquina (|dx|=2 ∧ |dz|=2, dy=0): EXENTA de LOS → cuenta.
        w.set(98, 40, 98, crate::blocks::BOOKSHELF);
        assert_eq!(count_bookshelves(&w, table), 1, "esquina exenta");
        // Adyacente al mismo nivel (dx=1, dy=0): la celda delante es
        // la mesa (opaca) → NO cuenta (interpretación congelada).
        w.set(98, 40, 98, crate::blocks::AIR);
        w.set(97, 40, 96, crate::blocks::BOOKSHELF);
        assert_eq!(count_bookshelves(&w, table), 0, "adyacente mismo nivel");
        // Adyacente UN NIVEL ARRIBA (dy=1): celda delante = aire sobre
        // la mesa → cuenta.
        w.set(97, 40, 96, crate::blocks::AIR);
        w.set(97, 41, 96, crate::blocks::BOOKSHELF);
        assert_eq!(count_bookshelves(&w, table), 1, "adyacente dy=1");
        // A distancia 2 mismo nivel con hueco en medio: cuenta.
        w.set(97, 41, 96, crate::blocks::AIR);
        w.set(98, 40, 96, crate::blocks::BOOKSHELF);
        assert_eq!(count_bookshelves(&w, table), 1, "distancia 2");
        // Anillo clásico (perímetro a distancia 2, dy=1): 16
        // posiciones, todas válidas (las 4 esquinas exentas de LOS;
        // el resto con la celda delante = aire alrededor/sobre la
        // mesa). Primero se limpia la anterior.
        w.set(98, 40, 96, crate::blocks::AIR);
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() != 2 && dz.abs() != 2 {
                    continue; // solo el perímetro a distancia 2.
                }
                w.set(96 + dx, 41, 96 + dz, crate::blocks::BOOKSHELF);
            }
        }
        assert_eq!(count_bookshelves(&w, table), 16, "anillo clásico = 16");
        // Tope 30 ("stops counting at thirty"): segunda capa (dy=0) →
        // 32 válidas → tope 30.
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() != 2 && dz.abs() != 2 {
                    continue;
                }
                w.set(96 + dx, 40, 96 + dz, crate::blocks::BOOKSHELF);
            }
        }
        assert_eq!(count_bookshelves(&w, table), 30, "tope 30");
    }
    #[test]
    fn mejora2_armor_enchantments_categories_conflicts_and_ranges() {
        // Categorías por pieza (wiki Enchantable item).
        let helm = category_of(items::IRON_HELMET).unwrap();
        assert!(helm.contains(&PROTECTION));
        assert!(helm.contains(&RESPIRATION));
        assert!(helm.contains(&AQUA_AFFINITY));
        assert!(!helm.contains(&FEATHER_FALLING));
        let chest = category_of(items::DIAMOND_CHESTPLATE).unwrap();
        assert!(chest.contains(&PROTECTION));
        assert!(!chest.contains(&RESPIRATION));
        assert!(!chest.contains(&AQUA_AFFINITY));
        assert!(!chest.contains(&FEATHER_FALLING));
        let pants = category_of(items::LEATHER_PANTS).unwrap();
        assert!(!pants.contains(&FEATHER_FALLING));
        let boots = category_of(items::DIAMOND_BOOTS).unwrap();
        assert!(boots.contains(&FEATHER_FALLING));
        assert!(!boots.contains(&RESPIRATION));
        assert!(enchantable(items::LEATHER_CAP));
        assert!(enchantable(items::GOLDEN_BOOTS));
        // Rangos muestreados de la tabla wiki de armadura.
        assert_eq!(RANGES[PROTECTION][3], Some((34, 45)));
        assert_eq!(RANGES[PROTECTION][4], None);
        assert_eq!(RANGES[FIRE_PROTECTION][0], Some((10, 18)));
        assert_eq!(RANGES[FEATHER_FALLING][3], Some((23, 30)));
        assert_eq!(RANGES[BLAST_PROTECTION][1], Some((13, 21)));
        assert_eq!(RANGES[PROJECTILE_PROTECTION][0], Some((3, 9)));
        assert_eq!(RANGES[RESPIRATION][2], Some((30, 60)));
        assert_eq!(RANGES[RESPIRATION][3], None);
        assert_eq!(RANGES[AQUA_AFFINITY][0], Some((1, 41)));
        // Conflicto entre las cuatro protecciones.
        let list = possible_list(boots, 30, set(0, PROTECTION, 2));
        assert!(!list.iter().any(|(k, _)| is_protection_kind(*k)));
        assert!(list.iter().any(|(k, _)| *k == FEATHER_FALLING));
        let list2 = possible_list(boots, 30, 0);
        assert!(list2.iter().any(|(k, _)| *k == PROTECTION));
        assert!(list2.iter().any(|(k, _)| *k == BLAST_PROTECTION));
        // Yelmo con Respiración/Aqua puede convivir con una protección.
        let mut e = set(0, RESPIRATION, 3);
        assert_eq!(get(e, RESPIRATION), 3);
        e = add(e, AQUA_AFFINITY, 1);
        e = add(e, PROTECTION, 4);
        assert_eq!(describe(e), vec!["Protection IV", "Respiration III", "Aqua Affinity I"]);
        // 7 encantamientos de armadura caben en u64.
        let mut armor_full = 0u64;
        for k in PROTECTION..ENCH_COUNT {
            armor_full = add(armor_full, k, MAX_LEVEL[k]);
        }
        for k in PROTECTION..ENCH_COUNT {
            assert_eq!(get(armor_full, k), MAX_LEVEL[k]);
        }
    }

}