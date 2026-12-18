//! Simulación de redstone y mecanismos (Fase 12 del roadmap): mineral,
//! cable, antorcha (inversor + fundición), palanca, botón, placas de
//! presión, puerta de madera y repetidor.
//!
//! Wiki: [Redstone Ore], [Redstone Wire], [Redstone Torch], [Lever],
//! [Button], [Pressure Plates], [Wooden Door], [Redstone Repeater]
//! (`.wiki_research/*_2011.*`, revisiones de noviembre de 2011).
//!
//! # Modelo
//!
//! - **El estado fino viaja en el ID del bloque** (ver `blocks.rs`): el
//!   nivel del cable (0..15), la dirección/retardo/estado del repetidor y
//!   abierto/cerrado de la puerta. Así el guardado no necesita arrays
//!   extra (igual que los niveles de fluido de la Fase 11).
//! - **Estado transitorio** (lo que NO se persiste): temporizadores de
//!   botones, historial de conmutaciones de antorchas (fundición),
//!   minerales brillantes, retardo pendiente de repetidores y placas
//!   pisadas. Vive en [`RedstoneState`] (campo `rs` de [`World`]) y se
//!   reconstruye al cargar (ver [`scan_on_load`]).
//! - **Propagación del cable** (wiki Redstone Wire: "Power will only
//!   travel through 15 blocks"): una fuente alimenta el cable adyacente a
//!   15; cada celda siguiente resta 1 (la celda a 15 bloques llega con
//!   nivel 0). BFS desde las fuentes por la conectividad del cable
//!   (vecinos horizontales con `|Δy| ≤ 1`).
//! - **Antorcha = inversor NOT** (wiki Redstone Torch: "It acts as an
//!   inverter, or NOT-gate ... and turns off when any adjacent switch,
//!   lever, wire or pressure plate is turned on"). Simplificación
//!   documentada: la antorcha NO se invierte por el cable que ella misma
//!   alimenta (el nivel del cable se recalcula EXCLUYENDO su propia
//!   siembra). **Fundición** (wiki: "burn out when switched between the on
//!   and off states too often (8 or more off-on-cycles within 100 ticks)"):
//!   ≥8 conmutaciones en una ventana de 100 ticks la fuerza a apagarse
//!   hasta que la ventana tenga ≤7.
//! - **Repetidor** (wiki Redstone Repeater): repetidor + diodo + retardo.
//!   Acepta entrada solo por detrás (`pos - facing`) y emite por delante
//!   (`pos + facing`) cuando está activo; refresca la señal a 15. El
//!   retardo (1-4 ticks, ajustable con clic derecho) se aplica con una
//!   cuenta atrás transitoria.
//! - **Puerta de madera** (wiki Wooden Door): OCUPA DOS CELDAS. El clic la
//!   conmuta; la redstone la fuerza a abrir y al retirar la alimentación
//!   se cierra (comportamiento BUD de 1.0). Romper una celda elimina las
//!   dos. Simplificación documentada: la celda abierta NO se mallaa (queda
//!   invisible; no hay panel pivotante).
//! - **Placas de presión** (wiki Pressure Plates): la de MADERA la activan
//!   jugadores, mobs E ítems tirados; la de PIEDRA solo jugadores y mobs.
//!   Se recomputan por tick a partir de las cajas de las entidades.
//!
//! # Actualización dirigida por eventos
//!
//! Igual que los fluidos (Fase 11): NO hay escaneo global por tick. Cada
//! edición de bloque programa las celdas afectadas ([`on_block_changed`],
//! hook de `World::set`); el tick solo procesa lo pendiente ([`tick`]) y
//! recalcula la red ([`recompute_network`], BFS desde las fuentes).
//!
//! # Notas de préstamos (borrowck)
//!
//! [`RedstoneState`] vive dentro de [`World`], así que todas las funciones
//! de aquí toman `&World` / `&mut World` y acceden a `world.rs` por
//! campo; NUNCA se retiene un préstamo largo de `world.rs` mientras se
//! llama a un método de `World` (evita el conflicto de préstamos).

use crate::blocks;
use crate::world::World;
use macroquad::math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

/// Posición de bloque (coordenadas globales).
pub type Pos = (i32, i32, i32);

/// Las 6 vecinas ortogonales.
const DIRS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Las 4 direcciones horizontales (sin componente Y).
const HORIZONTAL_DIRS: [(i32, i32, i32); 4] = [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)];

/// Iteraciones de punto fijo por recálculo de red (antorchas/puertas se
/// conmutan en el momento; los repetidores llevan retardo y se procesan
/// por cuenta atrás en el tick).
const MAX_ITER: u32 = 8;
/// Ventana de la fundición de antorchas (wiki: "within 100 ticks").
const BURNOUT_WINDOW: u64 = 100;
/// Umbral de conmutaciones para fundir (wiki: "8 or more off-on-cycles").
const BURNOUT_THRESHOLD: usize = 8;
/// Ticks que brilla el mineral de redstone al pisarlo/clicarlo
/// (wiki Redstone Ore: "level 9 light for 3 seconds" = 60 ticks).
pub const GLOW_TICKS: u32 = 60;

/// Estado transitorio de un repetidor (lo que no viaja en el ID).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RepeaterInfo {
    /// Ticks restantes hasta aplicar el cambio de salida (None = estable).
    pub pending: Option<u32>,
    /// Estado de salida que se aplicará cuando la cuenta atrás llegue a 0.
    pub target_on: bool,
}

/// Todo el estado transitorio de la redstone (campo `rs` de [`World`]).
pub struct RedstoneState {
    /// Guarda de reentrancia: mientras la red se reescribe, el hook de
    /// `World::set` NO vuelve a programar actualizaciones (evita bucles).
    pub updating: bool,
    /// Celdas que disparan un recálculo de red en el próximo tick.
    pub pending: BTreeSet<Pos>,
    /// TODAS las posiciones con un componente de redstone colocado
    /// (cable, antorcha, palanca, botón, placa, repetidor, puerta). Se
    /// mantiene en [`on_block_changed`] y en [`scan_on_load`]; el
    /// recálculo solo itera sobre este conjunto (pequeño) + vecindad.
    pub components: BTreeSet<Pos>,
    /// Temporizadores de botones: posición -> ticks restantes del pulso.
    pub buttons: BTreeMap<Pos, u32>,
    /// Historial de conmutaciones de antorchas (fundición): posición ->
    /// ticks de juego en los que cambió de estado (solo los últimos 100).
    pub torch_history: BTreeMap<Pos, Vec<u64>>,
    /// Minerales brillantes: posición -> ticks restantes de brillo.
    pub glow: BTreeMap<Pos, u32>,
    /// Cuenta atrás de repetidores: posición -> info transitoria.
    pub repeaters: BTreeMap<Pos, RepeaterInfo>,
    /// Placas pisadas actualmente (se recomputan por tick desde las
    /// entidades; el estado NO viaja en el ID de la placa).
    pub plates_pressed: BTreeSet<Pos>,
    /// Puertas (celda inferior) forzadas abiertas por redstone ahora
    /// mismo; al perderla se cierran (BUD de 1.0).
    pub doors_powered: BTreeSet<Pos>,
    /// Trampillas forzadas abiertas por redstone ahora mismo (Fase
    /// 21B; wiki Trapdoor_2011: «Redstone in its charged state will
    /// cause the trapdoor open»); al perderla se cierran (mismo BUD
    /// de 1.0 que las puertas).
    pub trapdoors_powered: BTreeSet<Pos>,
    /// TODAS las posiciones con un raíl colocado (Fase 12B; cualquier
    /// tipo). Se mantiene en `on_block_changed` y `scan_on_load`; el
    /// encendido de raíles propulsados solo itera sobre este conjunto.
    pub rail_cells: BTreeSet<Pos>,
    /// Raíles propulsados ENCENDIDOS ahora mismo (Fase 12B; transitorio,
    /// NO viaja en el ID del bloque). Lo recomputa `recompute_network`
    /// (wiki Powered Rail: señal por 11 casillas como una puerta +
    /// propagación por la misma vía hasta 9 bloques). El mallado tiñe
    /// el acero de dorado.
    pub rails_lit: BTreeSet<Pos>,
    /// Raíles de detector con una vagoneta encima ahora mismo (Fase
    /// 12B; wiki Detector Rail: genera señal "like pressure plates").
    /// Se recomputa por tick desde las posiciones de las vagonetas.
    pub carts_on_detector: BTreeSet<Pos>,
    /// Fase 23 (wiki TNT): posiciones con bloque TNT colocado y las que
    /// ya recibieron corriente (flanco de subida → se encienden).
    pub tnt_cells: BTreeSet<Pos>,
    pub tnt_powered: BTreeSet<Pos>,
    /// Reloj de ticks de redstone (para la ventana de fundición).
    pub tick: u64,
}

impl RedstoneState {
    pub fn new() -> RedstoneState {
        RedstoneState {
            updating: false,
            pending: BTreeSet::new(),
            components: BTreeSet::new(),
            buttons: BTreeMap::new(),
            torch_history: BTreeMap::new(),
            glow: BTreeMap::new(),
            repeaters: BTreeMap::new(),
            plates_pressed: BTreeSet::new(),
            doors_powered: BTreeSet::new(),
            trapdoors_powered: BTreeSet::new(),
            rail_cells: BTreeSet::new(),
            rails_lit: BTreeSet::new(),
            carts_on_detector: BTreeSet::new(),
            tnt_cells: BTreeSet::new(),
            tnt_powered: BTreeSet::new(),
            tick: 0,
        }
    }

    /// ¿Hay algo transitorio que procesar (aunque la red esté estable)?
    pub fn has_transient(&self) -> bool {
        !self.buttons.is_empty()
            || !self.glow.is_empty()
            || self.repeaters.values().any(|r| r.pending.is_some())
    }
}

/// Programa una actualización de red en `pos`.
fn schedule(world: &mut World, pos: Pos) {
    world.rs.pending.insert(pos);
}

/// ¿La celda `pos` contiene una fuente que alimenta el cable adyacente?
/// (palanca ON, botón presionado, placa pisada, antorcha ON). `exclude` es
/// la antorcha cuya siembra propia se ignora (la antorcha no se invierte
/// por el cable que ella misma alimenta).
fn neighbor_is_source(world: &World, pos: Pos, exclude: Option<Pos>) -> bool {
    let id = world.get(pos.0, pos.1, pos.2);
    if blocks::is_lever(id) {
        return id == blocks::LEVER_ON;
    }
    if blocks::is_button(id) {
        return id == blocks::STONE_BUTTON_DOWN;
    }
    if blocks::is_plate(id) {
        return world.rs.plates_pressed.contains(&pos);
    }
    if blocks::is_rs_torch(id) {
        return id == blocks::REDSTONE_TORCH_ON && Some(pos) != exclude;
    }
    if blocks::is_detector_rail(id) {
        // Fase 12B (wiki Detector Rail): con una vagoneta encima genera
        // señal "like pressure plates".
        return world.rs.carts_on_detector.contains(&pos);
    }
    false
}

/// ¿`b` es un cable conectado horizontalmente a `a` (|Δy| ≤ 1)?
fn wire_connected(world: &World, a: Pos, b: Pos) -> bool {
    if !blocks::is_wire(world.get(b.0, b.1, b.2)) {
        return false;
    }
    let (dx, dy, dz) = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
    (dx != 0 || dz != 0) && dy.abs() <= 1
}

/// Vecinos cable-conectados de `pos` (horizontal, |Δy| ≤ 1).
fn wire_neighbors(world: &World, pos: Pos) -> Vec<Pos> {
    let mut out = Vec::with_capacity(12);
    for &(dx, _dy, dz) in &HORIZONTAL_DIRS {
        for dy in -1..=1 {
            let n = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            if wire_connected(world, pos, n) {
                out.push(n);
            }
        }
    }
    out
}

/// Direcciones de BRAZO del cable en `pos` para el mallado: conectividad
/// horizontal (|Δy| ≤ 1, la misma regla que la simulación). Orden:
/// +X, −X, +Z, −Z (igual que [`HORIZONTAL_DIRS`]).
pub fn wire_mesh_arms(world: &World, pos: Pos) -> [bool; 4] {
    let mut arms = [false; 4];
    for (i, &(dx, _dy, dz)) in HORIZONTAL_DIRS.iter().enumerate() {
        for dy in -1..=1 {
            let n = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
            if wire_connected(world, pos, n) {
                arms[i] = true;
                break;
            }
        }
    }
    arms
}

/// Mapa de alimentación de TODO el cable del mundo (posición -> nivel
/// 0..15). Lo usa el mallado para teñir el cable según su potencia
/// (wiki Redstone Wire: "Unpowered wire will appear dark red, and
/// powered wire will appear in shades bright red").
pub fn wire_power_map(world: &World) -> BTreeMap<Pos, u8> {
    compute_wire_power(world, None)
}

/// Celdas de salida (delante) de los repetidores ACTIVOS.
fn repeater_output_cells(world: &World) -> BTreeSet<Pos> {
    let mut out = BTreeSet::new();
    for &r in world.rs.components.iter() {
        let rid = world.get(r.0, r.1, r.2);
        if blocks::is_repeater(rid) && blocks::repeater_on(rid) {
            let (fx, fz) = blocks::repeater_vec(blocks::repeater_dir(rid));
            out.insert((r.0 + fx, r.1, r.2 + fz));
        }
    }
    out
}

/// Mapa de alimentación del cable: posición -> nivel (0..15) para CADA
/// cable del mundo (los no alimentados quedan a 0). BFS desde las fuentes:
/// el cable adyacente a una fuente (o la celda de salida de un repetidor
/// activo) se siembra a 15 y cada celda conectada resta 1 (wiki Redstone
/// Wire: "Power will only travel through 15 blocks"). `exclude` es la
/// antorcha cuya siembra propia se ignora.
fn compute_wire_power(world: &World, exclude: Option<Pos>) -> BTreeMap<Pos, u8> {
    let mut power: BTreeMap<Pos, u8> = BTreeMap::new();
    for &p in world.rs.components.iter() {
        if blocks::is_wire(world.get(p.0, p.1, p.2)) {
            power.insert(p, 0);
        }
    }
    let repeater_outputs = repeater_output_cells(world);
    // Siembra a 15. (Se collectan las celdas primero: iterar `power.keys()`
    // y a la vez insertar viola el prestamista.)
    let wire_cells: Vec<Pos> = power.keys().copied().collect();
    let mut queue: Vec<Pos> = Vec::new();
    for w in wire_cells {
        let mut seeded = repeater_outputs.contains(&w);
        if !seeded {
            for &(dx, dy, dz) in &DIRS {
                let n = (w.0 + dx, w.1 + dy, w.2 + dz);
                if neighbor_is_source(world, n, exclude) {
                    seeded = true;
                    break;
                }
            }
        }
        if seeded && power.get(&w).copied().unwrap_or(0) < blocks::WIRE_MAX_POWER {
            power.insert(w, blocks::WIRE_MAX_POWER);
            queue.push(w);
        }
    }
    // Propagación: cable con nivel p >= 1 siembra a sus conectados con
    // p-1 (puede llegar a 0; desde 0 ya no se propaga).
    let mut i = 0;
    while i < queue.len() {
        let w = queue[i];
        i += 1;
        let p = power.get(&w).copied().unwrap_or(0);
        if p < 1 {
            continue;
        }
        for n in wire_neighbors(world, w) {
            let np = p - 1;
            if power.get(&n).copied().unwrap_or(0) < np {
                power.insert(n, np);
                if np >= 1 {
                    queue.push(n);
                }
            }
        }
    }
    power
}

/// ¿La celda `pos` MISMA tiene señal de redstone? (es cable alimentado,
/// contiene una fuente directa —palanca ON, botón abajo, placa pisada,
/// antorcha ON—, o es la celda de salida de un repetidor activo). Lo usan
/// la entrada de repetidores y, a través de [`door_powered`], las puertas.
fn cell_powered(world: &World, power: &BTreeMap<Pos, u8>, pos: Pos) -> bool {
    let id = world.get(pos.0, pos.1, pos.2);
    if blocks::is_wire(id) {
        return power.get(&pos).copied().unwrap_or(0) >= 1;
    }
    if blocks::is_lever(id) {
        return id == blocks::LEVER_ON;
    }
    if blocks::is_button(id) {
        return id == blocks::STONE_BUTTON_DOWN;
    }
    if blocks::is_plate(id) {
        return world.rs.plates_pressed.contains(&pos);
    }
    if blocks::is_rs_torch(id) {
        return id == blocks::REDSTONE_TORCH_ON;
    }
    repeater_output_cells(world).contains(&pos)
}

/// ¿La puerta (celdas `bottom`/`top`) está alimentada? Wiki Wooden Door: se
/// abre con palancas/botones/placas/redstone; una línea de cable junto a la
/// puerta la alimenta. Basta con que ALGUNA de las 6 vecinas de cualquiera
/// de las dos celdas tenga señal.
fn door_powered(world: &World, power: &BTreeMap<Pos, u8>, bottom: Pos, top: Pos) -> bool {
    for &center in &[bottom, top] {
        for &(dx, dy, dz) in &DIRS {
            let n = (center.0 + dx, center.1 + dy, center.2 + dz);
            if cell_powered(world, power, n) {
                return true;
            }
        }
    }
    false
}

/// ¿El bloque `below` (la celda JUSTO DEBAJO de un cable) es un soporte
/// válido? Wiki Redstone Wire: "cannot be placed on glass or glass panes"
/// + el cable necesita bloque sólido debajo ("If Redstone wire over an air
/// block is powered, it breaks").
fn wire_support_valid(below: u8) -> bool {
    blocks::is_solid(below) && below != blocks::GLASS
}

/// Rompe un cable (pérdida de soporte o agua) SIN soltar polvo (wiki: el
/// agua lo destruye "without dropping Redstone Dust"). La rotura MANUAL la
/// gestiona `do_break` (main.rs) con su drop.
fn destroy_wire(world: &mut World, pos: Pos) {
    world.set(pos.0, pos.1, pos.2, blocks::AIR);
    world.rs.components.remove(&pos);
    schedule(world, pos);
}

/// Rompe una puerta de madera completa (las DOS celdas) por pérdida de
/// soporte (wiki Wooden Door: "Destroying the block beneath a door will
/// break it"). `bottom` es la celda inferior.
fn destroy_door(world: &mut World, bottom: Pos) {
    let top = (bottom.0, bottom.1 + 1, bottom.2);
    world.set(bottom.0, bottom.1, bottom.2, blocks::AIR);
    world.set(top.0, top.1, top.2, blocks::AIR);
    world.rs.components.remove(&bottom);
    world.rs.components.remove(&top);
    world.rs.doors_powered.remove(&bottom);
    schedule(world, bottom);
    schedule(world, top);
}

/// Hook de [`World::set`]: mantiene el conjunto de componentes, rompe
/// cables sin soporte / junto a agua y puertas sin soporte, y programa el
/// recálculo de la red afectada. Se llama con `rs.updating == false`;
/// durante su ejecución activa la guarda para que sus propias escrituras
/// NO reentren.
pub fn on_block_changed(world: &mut World, pos: Pos, old: u8, new: u8) {
    world.rs.updating = true;
    let (x, y, z) = pos;
    let mut need_update = false;

    // 1) Conjunto de componentes: alta/baja + limpieza de transitorios.
    // Fase 21B: la trampilla cuenta como componente (el portón NO —
    // «not affected by redstone»).
    let old_comp = blocks::is_redstone_component(old)
        || blocks::is_door(old)
        || blocks::is_trapdoor(old);
    let new_comp = blocks::is_redstone_component(new)
        || blocks::is_door(new)
        || blocks::is_trapdoor(new);
    if new_comp && !world.rs.components.contains(&pos) {
        world.rs.components.insert(pos);
        need_update = true;
    }
    if old_comp && !new_comp && world.rs.components.remove(&pos) {
        world.rs.buttons.remove(&pos);
        world.rs.torch_history.remove(&pos);
        world.rs.repeaters.remove(&pos);
        world.rs.plates_pressed.remove(&pos);
        if blocks::is_door_bottom(old) {
            world.rs.doors_powered.remove(&pos);
        }
        // Fase 21B: limpieza del transitorio de la trampilla.
        if blocks::is_trapdoor(old) {
            world.rs.trapdoors_powered.remove(&pos);
        }
        need_update = true;
    }
    // 1b) Fase 12B: conjunto de raíles (los propulsados se encienden con
    // redstone y los de detector con vagonetas; ver `update_rails_lit` /
    // `update_detectors`).
    let old_rail = blocks::is_rail(old);
    let new_rail = blocks::is_rail(new);
    if new_rail && !world.rs.rail_cells.contains(&pos) {
        world.rs.rail_cells.insert(pos);
        need_update = true;
    }
    if old_rail && !new_rail && world.rs.rail_cells.remove(&pos) {
        world.rs.rails_lit.remove(&pos);
        need_update = true;
    }
    // 1c) Fase 23: conjunto de bloques TNT (se encienden con corriente).
    if new == blocks::TNT && !world.rs.tnt_cells.contains(&pos) {
        world.rs.tnt_cells.insert(pos);
        need_update = true;
    }
    if old == blocks::TNT && new != blocks::TNT {
        world.rs.tnt_cells.remove(&pos);
        world.rs.tnt_powered.remove(&pos);
        need_update = true;
    }
    // Cambio de ESTADO interno de un componente (palanca on/off, botón
    // arriba/abajo, repetidor activo/inactivo, puerta abierta/cerrada,
    // antorcha on/off): puede afectar la red -> programar recálculo. (Los
    // cambios hechos DURANTE recompute con updating=true y no reentren.)
    if old_comp && new_comp && old != new {
        need_update = true;
    }

    // 2) ¿Hay un cable ENCIMA de `pos` que acaba de perder soporte?
    let above = (x, y + 1, z);
    if blocks::is_wire(world.get(above.0, above.1, above.2)) && !wire_support_valid(new) {
        destroy_wire(world, above);
        need_update = true;
    }
    // 2b) ¿Hay un RAÍL encima que acaba de perder su soporte sólido?
    // (wiki Rail: solo se coloca SOBRE un bloque; si el soporte
    // desaparece, el raíl cae). Sin drop, como el cable por agua
    // (simplificación documentada; el agua SÍ suelta el raíl, ver
    // `World.fluid_rail_drops`).
    if blocks::is_rail(world.get(above.0, above.1, above.2)) && !blocks::is_solid(new) {
        world.set(above.0, above.1, above.2, blocks::AIR);
        // La guarda `updating` evita que el hook recursal limpie los
        // conjuntos: se hacen aquí (mismo patrón que `destroy_wire`).
        world.rs.rail_cells.remove(&above);
        world.rs.rails_lit.remove(&above);
        need_update = true;
    }

    // 3) Agua en `pos` destruye los cables adyacentes (sin drop).
    if blocks::is_water(new) {
        for &(dx, dy, dz) in &DIRS {
            let n = (x + dx, y + dy, z + dz);
            if blocks::is_wire(world.get(n.0, n.1, n.2)) {
                destroy_wire(world, n);
                need_update = true;
            }
        }
    }

    // 4) ¿La celda INFERIOR de una puerta está ENCIMA de `pos` y acaba de
    //    perder su soporte sólido? -> se rompe la puerta entera.
    if blocks::is_door_bottom(world.get(x, y + 1, z)) && !blocks::is_solid(new) {
        destroy_door(world, (x, y + 1, z));
        need_update = true;
    }

    // 4b) Fase 21B (wiki Trapdoor_2011: «If that block is destroyed, the
    //    trapdoor will break off into a resource»): ¿alguna trampilla
    //    VECINA usa `pos` como soporte y `pos` acaba de dejar de ser
    //    sólida? -> se rompe la trampilla SILENCIOSAMENTE (sin drop: el
    //    hook no tiene contexto de drops; la rotura MANUAL con drop la
    //    gestiona `do_break` ANTES de poner AIR el soporte — patrón
    //    destroy_wire/destroy_door). El agua NUNCA sustituye un soporte
    //    sólido (sólo fluye hacia AIR), así que «water do not pass» y
    //    las trampillas sobreviven al agua (la wiki no dice lo
    //    contrario). La guarda `updating` evita la recursión del hook.
    if !blocks::is_solid(new) {
        for &(dx, dy, dz) in &DIRS {
            let n = (x + dx, y + dy, z + dz);
            let id = world.get(n.0, n.1, n.2);
            if !blocks::is_trapdoor(id) {
                continue;
            }
            let variant = world.variant_at(n.0, n.1, n.2);
            let support = blocks::trapdoor_support_cell(n.0, n.1, n.2, variant);
            if support != pos {
                continue;
            }
            world.set(n.0, n.1, n.2, blocks::AIR);
            // La guarda `updating` evita que el hook recursal limpie los
            // conjuntos: se hacen aquí explícitamente (mismo patrón que
            // `destroy_door`/`destroy_wire`).
            world.rs.components.remove(&n);
            world.rs.trapdoors_powered.remove(&n);
            need_update = true;
        }
    }

    if need_update {
        schedule(world, pos);
        for &(dx, dy, dz) in &DIRS {
            schedule(world, (x + dx, y + dy, z + dz));
        }
    }
    world.rs.updating = false;
}

/// ¿La antorcha en `torch_pos` está invertida (apagada) por alguna vecina?
/// `power` es el mapa de cable EXCLUYENDO la siembra de esta antorcha (así
/// no se invierte por el cable que ella misma alimenta).
fn is_inverted(world: &World, torch_pos: Pos, power: &BTreeMap<Pos, u8>) -> bool {
    for &(dx, dy, dz) in &DIRS {
        let n = (torch_pos.0 + dx, torch_pos.1 + dy, torch_pos.2 + dz);
        let id = world.get(n.0, n.1, n.2);
        if blocks::is_lever(id) && id == blocks::LEVER_ON {
            return true;
        }
        if blocks::is_button(id) && id == blocks::STONE_BUTTON_DOWN {
            return true;
        }
        if blocks::is_plate(id) && world.rs.plates_pressed.contains(&n) {
            return true;
        }
        if blocks::is_rs_torch(id) && id == blocks::REDSTONE_TORCH_ON {
            return true;
        }
        if blocks::is_wire(id) && power.get(&n).copied().unwrap_or(0) >= 1 {
            return true;
        }
    }
    false
}

/// Conmuta la antorcha en `pos` según inversión + fundición. Devuelve true
/// si cambió de estado. `power_excl` excluye la siembra propia de ESTA
/// antorcha.
fn update_torch(world: &mut World, pos: Pos, power_excl: &BTreeMap<Pos, u8>) -> bool {
    let id = world.get(pos.0, pos.1, pos.2);
    if !blocks::is_rs_torch(id) {
        return false;
    }
    let current_on = id == blocks::REDSTONE_TORCH_ON;
    let inverted = is_inverted(world, pos, power_excl);
    // Fundición (wiki Redstone Torch): ≥8 conmutaciones en 100 ticks ->
    // fuerza a apagarse hasta que la ventana tenga ≤7.
    let now = world.rs.tick;
    let mut burnt = false;
    if let Some(hist) = world.rs.torch_history.get_mut(&pos) {
        hist.retain(|&t| now >= t && now - t < BURNOUT_WINDOW);
        burnt = hist.len() >= BURNOUT_THRESHOLD;
        if hist.is_empty() {
            // Ventana expirada: no dejar entradas vacías colgando.
            world.rs.torch_history.remove(&pos);
        }
    }
    let desired_on = if burnt { false } else { !inverted };
    if desired_on == current_on {
        return false;
    }
    world.rs.torch_history.entry(pos).or_default().push(now);
    let new_id = if desired_on {
        blocks::REDSTONE_TORCH_ON
    } else {
        blocks::REDSTONE_TORCH_OFF
    };
    world.set(pos.0, pos.1, pos.2, new_id);
    true
}

/// Abre/cierra la puerta completa (las dos celdas).
fn set_door(world: &mut World, bottom: Pos, open: bool) {
    let top = (bottom.0, bottom.1 + 1, bottom.2);
    let (b_id, t_id) = if open {
        (blocks::WOOD_DOOR_OPEN_BOTTOM, blocks::WOOD_DOOR_OPEN_TOP)
    } else {
        (blocks::WOOD_DOOR_CLOSED_BOTTOM, blocks::WOOD_DOOR_CLOSED_TOP)
    };
    world.set(bottom.0, bottom.1, bottom.2, b_id);
    world.set(top.0, top.1, top.2, t_id);
}

/// Aplica la alimentación de red a las puertas: la redstone la fuerza a
/// abrir; al retirarla, se cierra SI la había forzado la red (BUD 1.0). Una
/// puerta abierta manualmente (sin red) permanece abierta.
fn update_doors(world: &mut World, power: &BTreeMap<Pos, u8>) -> bool {
    let mut changed = false;
    let doors: Vec<Pos> = world
        .rs
        .components
        .iter()
        .copied()
        .filter(|&p| blocks::is_door_bottom(world.get(p.0, p.1, p.2)))
        .collect();
    for bottom in doors {
        let top = (bottom.0, bottom.1 + 1, bottom.2);
        let powered = door_powered(world, power, bottom, top);
        let id = world.get(bottom.0, bottom.1, bottom.2);
        let currently_open = id == blocks::WOOD_DOOR_OPEN_BOTTOM;
        if powered && !currently_open {
            set_door(world, bottom, true);
            world.rs.doors_powered.insert(bottom);
            changed = true;
        } else if !powered && world.rs.doors_powered.contains(&bottom) {
            set_door(world, bottom, false);
            world.rs.doors_powered.remove(&bottom);
            changed = true;
        }
    }
    changed
}

/// Fase 21B (wiki Trapdoor_2011: «Redstone in its charged state will
/// cause the trapdoor open. Conversely, redstone in its uncharged state
/// will close it»): ¿hay redstone alimentando alguna de las 6 celdas
/// adyacentes a la trampilla? (mismo criterio que `door_powered`).
fn trapdoor_powered(world: &World, power: &BTreeMap<Pos, u8>, pos: Pos) -> bool {
    for &(dx, dy, dz) in &DIRS {
        let n = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
        if cell_powered(world, power, n) {
            return true;
        }
    }
    false
}

/// Fase 21B: aplica la alimentación de red a las trampillas — espejo
/// EXACTO de `update_doors` (BUD 1.0): alimentada → abre + anota en
/// `trapdoors_powered`; sin alimentación → cierra SÓLO si la había
/// forzado la red. Una trampilla abierta manualmente (sin red) permanece
/// abierta. El estado viaja en la VARIANTE (bit open), no en el ID.
fn update_trapdoors(world: &mut World, power: &BTreeMap<Pos, u8>) -> bool {
    let mut changed = false;
    let trapdoors: Vec<Pos> = world
        .rs
        .components
        .iter()
        .copied()
        .filter(|&p| blocks::is_trapdoor(world.get(p.0, p.1, p.2)))
        .collect();
    for pos in trapdoors {
        let powered = trapdoor_powered(world, power, pos);
        let variant = world.variant_at(pos.0, pos.1, pos.2);
        let open = blocks::trapdoor_is_open(variant);
        if powered && !open {
            world.set_variant(
                pos.0,
                pos.1,
                pos.2,
                blocks::trapdoor_toggle_open(variant),
            );
            world.rs.trapdoors_powered.insert(pos);
            changed = true;
        } else if !powered && world.rs.trapdoors_powered.contains(&pos) {
            world.set_variant(
                pos.0,
                pos.1,
                pos.2,
                blocks::trapdoor_toggle_open(variant),
            );
            world.rs.trapdoors_powered.remove(&pos);
            changed = true;
        }
    }
    changed
}

/// Programa las cuentas atrás de los repetidores según su entrada (no
/// conmuta aquí: el cambio se aplica cuando la cuenta llega a 0, en el
/// tick). Wiki Redstone Repeater: entrada solo por detrás, retardo 1-4.
fn update_repeaters_pending(world: &mut World, power: &BTreeMap<Pos, u8>) {
    let repeaters: Vec<Pos> = world
        .rs
        .components
        .iter()
        .copied()
        .filter(|&p| blocks::is_repeater(world.get(p.0, p.1, p.2)))
        .collect();
    for pos in repeaters {
        let id = world.get(pos.0, pos.1, pos.2);
        if !blocks::is_repeater(id) {
            continue;
        }
        let dir = blocks::repeater_dir(id);
        let delay = blocks::repeater_delay(id);
        let current_on = blocks::repeater_on(id);
        let (fx, fz) = blocks::repeater_vec(dir);
        let input_pos = (pos.0 - fx, pos.1, pos.2 - fz);
        let input_powered = cell_powered(world, power, input_pos);
        let info = world
            .rs
            .repeaters
            .entry(pos)
            .or_insert(RepeaterInfo {
                pending: None,
                target_on: current_on,
            });
        if input_powered == current_on {
            info.pending = None;
            info.target_on = current_on;
        } else if info.pending.is_none() || info.target_on != input_powered {
            info.pending = Some(delay as u32);
            info.target_on = input_powered;
        }
    }
}

/// Escribe el nivel del cable de vuelta en su ID (el estado fino viaja en
/// el ID del bloque: cable 36..=51 = potencia 0..15). Solo toca las celdas
/// cuyo nivel difiere; ocurre con `updating=true` (sin reentrar el hook).
fn apply_wire_power(world: &mut World, power: &BTreeMap<Pos, u8>) {
    for (&pos, &p) in power.iter() {
        let id = world.get(pos.0, pos.1, pos.2);
        if blocks::is_wire(id) && blocks::wire_power(id) != p {
            world.set(pos.0, pos.1, pos.2, blocks::wire_id(p));
        }
    }
}

/// Fase 23 (wiki TNT): enciende los bloques TNT que reciben corriente
/// por primera vez (flanco de subida). El bloque se retira y se crea una
/// entidad primed con mecha de 80 ticks (4 s). Se llama desde
/// `recompute_network` con `rs.updating == true`.
fn update_tnt(world: &mut World, power: &BTreeMap<Pos, u8>) {
    let cells: Vec<Pos> = world.rs.tnt_cells.iter().copied().collect();
    for p in cells {
        if world.get(p.0, p.1, p.2) != blocks::TNT {
            world.rs.tnt_cells.remove(&p);
            world.rs.tnt_powered.remove(&p);
            continue;
        }
        let mut powered = false;
        for &(dx, dy, dz) in &DIRS {
            let n = (p.0 + dx, p.1 + dy, p.2 + dz);
            if cell_powered(world, power, n) {
                powered = true;
                break;
            }
        }
        if powered && !world.rs.tnt_powered.contains(&p) {
            world.rs.tnt_cells.remove(&p);
            world.rs.tnt_powered.remove(&p);
            world.set(p.0, p.1, p.2, blocks::AIR);
            world.prime_tnt(p.0 as f32 + 0.5, p.1 as f32 + 0.5, p.2 as f32 + 0.5, 80);
        } else if !powered {
            world.rs.tnt_powered.remove(&p);
        }
    }
}

/// Recalcula TODA la red: BFS del cable desde las fuentes, conmutación de
/// antorchas (punto fijo) y puertas, y programación de las cuentas atrás
/// de repetidores. Solo se llama con `pending` no vacío (el tick lo
/// decide). Limpia `pending` al terminar.
pub fn recompute_network(world: &mut World) {
    if world.rs.updating {
        return;
    }
    world.rs.updating = true;
    for _iter in 0..MAX_ITER {
        let mut changed = false;
        // Antorchas: cada una con su propia siembra excluida.
        let torches: Vec<Pos> = world
            .rs
            .components
            .iter()
            .copied()
            .filter(|&p| blocks::is_rs_torch(world.get(p.0, p.1, p.2)))
            .collect();
        for &t in &torches {
            if !blocks::is_rs_torch(world.get(t.0, t.1, t.2)) {
                continue;
            }
            let power_excl = compute_wire_power(world, Some(t));
            if update_torch(world, t, &power_excl) {
                changed = true;
            }
        }
        // Puertas con el mapa completo.
        let power = compute_wire_power(world, None);
        if update_doors(world, &power) {
            changed = true;
        }
        // Fase 21B: trampillas con el mismo mapa (BUD 1.0 como puertas).
        if update_trapdoors(world, &power) {
            changed = true;
        }
        if !changed {
            break;
        }
    }
    // Mapa final: el nivel del cable se escribe de vuelta en los IDs y se
    // programan las cuentas atrás de los repetidores (no conmuta aquí).
    let power = compute_wire_power(world, None);
    apply_wire_power(world, &power);
    update_repeaters_pending(world, &power);
    // Fase 12B: encendido de raíles propulsados (con el mapa final de
    // cable para las siembras; marca los chunks sucios si cambia el
    // aspecto del mallado).
    update_rails_lit(world, &power);
    update_tnt(world, &power);
    world.rs.updating = false;
    world.rs.pending.clear();
}

/// Fase 12B — Encendido de raíles propulsados (transitorio
/// `rs.rails_lit`; el mallado tiñe el acero de dorado). Wiki Powered
/// Rail §Powering:
/// - la señal llega por cualquiera de las SEIS posiciones adyacentes
///   "in the same ways that redstone wire is powered" (fuente directa o
///   cable con nivel ≥ 1);
/// - además por las CINCO posiciones inmediatamente por ENCIMA de las
///   adyacentes (11 casillas en total, "just like a door");
/// - se propaga a raíles propulsados adyacentes de la MISMA VÍA hasta
///   9 bloques de la fuente (1 directa + 8 en cadena);
/// - un raíl de detector con vagoneta encima también alimenta (es una
///   fuente en `neighbor_is_source`).
fn update_rails_lit(world: &mut World, power: &BTreeMap<Pos, u8>) {
    // ¿La celda `c` tiene señal (fuente directa o cable ≥ 1)?
    let cell_has_power = |world: &World, c: Pos| -> bool {
        if neighbor_is_source(world, c, None) {
            return true;
        }
        blocks::is_wire(world.get(c.0, c.1, c.2))
            && power.get(&c).copied().unwrap_or(0) >= 1
    };
    let mut lit: BTreeSet<Pos> = BTreeSet::new();
    let mut queue: Vec<(Pos, i32)> = Vec::new();
    // Siembras: raíles propulsados con señal en sus 11 casillas.
    let rails: Vec<Pos> = world
        .rs
        .rail_cells
        .iter()
        .copied()
        .filter(|&p| blocks::is_powered_rail(world.get(p.0, p.1, p.2)))
        .collect();
    for &p in &rails {
        let mut seeded = false;
        // Las 6 adyacentes.
        for &(dx, dy, dz) in &DIRS {
            if cell_has_power(world, (p.0 + dx, p.1 + dy, p.2 + dz)) {
                seeded = true;
                break;
            }
        }
        // Las 5 posiciones inmediatamente encima de las adyacentes
        // (la encima de "abajo" es la propia celda: se excluye).
        if !seeded {
            let above = [
                (p.0, p.1 + 2, p.2),
                (p.0 + 1, p.1 + 1, p.2),
                (p.0 - 1, p.1 + 1, p.2),
                (p.0, p.1 + 1, p.2 + 1),
                (p.0, p.1 + 1, p.2 - 1),
            ];
            for c in above {
                if cell_has_power(world, c) {
                    seeded = true;
                    break;
                }
            }
        }
        if seeded {
            lit.insert(p);
            queue.push((p, 0));
        }
    }
    // Propagación por la vía (conectividad de raíles: horizontal +
    // pendientes) hasta 9 raíles totales (profundidad ≤ 8).
    let mut i = 0;
    while i < queue.len() {
        let (p, depth) = queue[i];
        i += 1;
        if depth >= 8 {
            continue;
        }
        let shape = crate::minecarts::rail_shape(world, p);
        for (d, dy) in shape.connections() {
            let (dx, dz) = crate::minecarts::DIR_XZ[d];
            let n = (p.0 + dx, p.1 + dy, p.2 + dz);
            if blocks::is_powered_rail(world.get(n.0, n.1, n.2)) && !lit.contains(&n) {
                lit.insert(n);
                queue.push((n, depth + 1));
            }
        }
    }
    // Si cambió el encendido, los chunks afectados se remallan (el
    // acero pasa de plateado a dorado) y se notifica.
    if lit != world.rs.rails_lit {
        let touched: Vec<Pos> = world.rs.rails_lit.union(&lit).copied().collect();
        for p in touched {
            world.mark_dirty(p.0, p.1, p.2);
        }
        world.rs.rails_lit = lit;
    }
}

/// Fase 12B — Recomputa qué raíles de detector tienen una vagoneta
/// encima (wiki Detector Rail: "generates a redstone signal ... like
/// pressure plates"). Lo llama [`tick`] con las posiciones de las
/// vagonetas; si el conjunto cambia, programa el recálculo de la red.
fn update_detectors(world: &mut World, carts: &[Vec3]) {
    let detectors: Vec<Pos> = world
        .rs
        .rail_cells
        .iter()
        .copied()
        .filter(|&p| blocks::is_detector_rail(world.get(p.0, p.1, p.2)))
        .collect();
    let mut new_set: BTreeSet<Pos> = BTreeSet::new();
    for &d in &detectors {
        for &c in carts {
            let cell = (c.x.floor() as i32, c.y.floor() as i32, c.z.floor() as i32);
            if cell == d {
                new_set.insert(d);
                break;
            }
        }
    }
    if new_set != world.rs.carts_on_detector {
        world.rs.carts_on_detector = new_set;
        for &d in &detectors {
            schedule(world, d);
        }
    }
}

/// Fase 12B: tras CARGAR un mundo con vagonetas persistidas, actualiza
/// los raíles de detector con sus posiciones (`scan_on_load` no las
/// recibe) y asienta la red.
pub fn refresh_detectors_on_load(world: &mut World, carts: &[Vec3]) {
    update_detectors(world, carts);
    if !world.rs.pending.is_empty() {
        recompute_network(world);
    }
}

/// Recomputa QUÉ placas están pisadas a partir de las entidades. La caja
/// de los pies de jugador/mobs coincide con la celda de la placa; la placa
/// de MADERA además la activan los ítems tirados (wiki Pressure Plates:
/// "A dropped item ... on a wooden plate (stone plates are not affected)").
/// Si el conjunto cambia, programa el recálculo.
fn update_plates(world: &mut World, standers: &[Vec3], items: &[Vec3]) {
    let plates: Vec<Pos> = world
        .rs
        .components
        .iter()
        .copied()
        .filter(|&p| blocks::is_plate(world.get(p.0, p.1, p.2)))
        .collect();
    let mut new_pressed: BTreeSet<Pos> = BTreeSet::new();
    for &plate in &plates {
        let wooden = world.get(plate.0, plate.1, plate.2) == blocks::WOOD_PLATE;
        let mut pressed = false;
        for &e in standers {
            let cell = (e.x.floor() as i32, e.y.floor() as i32, e.z.floor() as i32);
            if cell == plate {
                pressed = true;
                break;
            }
        }
        if !pressed && wooden {
            for &d in items {
                let cell = (d.x.floor() as i32, d.y.floor() as i32, d.z.floor() as i32);
                if cell == plate {
                    pressed = true;
                    break;
                }
            }
        }
        if pressed {
            new_pressed.insert(plate);
        }
    }
    if new_pressed != world.rs.plates_pressed {
        world.rs.plates_pressed = new_pressed;
        for &plate in &plates {
            schedule(world, plate);
        }
    }
}

/// Un jugador/mob sobre mineral de redstone lo hace BRILLAR (wiki Redstone
/// Ore: "an Entity moves or falls on Redstone ore ... emit level 9 light
/// for 3 seconds"). La caja de pies del mob/apoyo se apoya sobre el mineral
/// (la celda debajo de los pies).
fn glow_ore_stepped(world: &mut World, standers: &[Vec3]) {
    for &e in standers {
        let fx = e.x.floor() as i32;
        let fy = e.y.floor() as i32;
        let fz = e.z.floor() as i32;
        let below = (fx, fy - 1, fz);
        if world.get(below.0, below.1, below.2) == blocks::REDSTONE_ORE
            && !world.rs.glow.contains_key(&below)
        {
            world.set(below.0, below.1, below.2, blocks::GLOWING_REDSTONE_ORE);
            world.rs.glow.insert(below, GLOW_TICKS);
        }
    }
}

/// Avanza un tick de redstone (20 Hz). Procesa: temporizadores de botones,
/// brillo de minerales, cuentas atrás de repetidores, placas pisadas,
/// mineral encendido al pisarlo y raíles de detector con vagoneta;
/// después recalcula la red si algo cambió.
///
/// `standers` = posiciones de los PIESES de jugador y mobs; `items` =
/// posiciones de los ítems tirados (solo activan la placa de madera);
/// `carts` = posiciones de las vagonetas (Fase 12B: raíles de detector).
pub fn tick(world: &mut World, standers: &[Vec3], items: &[Vec3], carts: &[Vec3]) {
    world.rs.tick = world.rs.tick.wrapping_add(1);

    // 1) Botones: cuenta atrás del pulso; al llegar a 0 saltan solos.
    let mut release: Vec<Pos> = Vec::new();
    for (&pos, ticks) in world.rs.buttons.iter_mut() {
        *ticks = ticks.saturating_sub(1);
        if *ticks == 0 {
            release.push(pos);
        }
    }
    for pos in release {
        world.rs.buttons.remove(&pos);
        if world.get(pos.0, pos.1, pos.2) == blocks::STONE_BUTTON_DOWN {
            // world.set programa el recálculo (cambio de estado interno).
            world.set(pos.0, pos.1, pos.2, blocks::STONE_BUTTON_UP);
        }
    }

    // 2) Minerales brillantes: al expirar vuelven a mineral normal.
    let mut revert: Vec<Pos> = Vec::new();
    for (&pos, ticks) in world.rs.glow.iter_mut() {
        *ticks = ticks.saturating_sub(1);
        if *ticks == 0 {
            revert.push(pos);
        }
    }
    for pos in revert {
        world.rs.glow.remove(&pos);
        if world.get(pos.0, pos.1, pos.2) == blocks::GLOWING_REDSTONE_ORE {
            world.set(pos.0, pos.1, pos.2, blocks::REDSTONE_ORE);
        }
    }

    // 3) Repetidores: cuenta atrás del retardo; al llegar a 0 conmuta.
    let mut to_switch: Vec<(Pos, bool)> = Vec::new();
    for (&pos, info) in world.rs.repeaters.iter_mut() {
        if let Some(p) = info.pending {
            if p <= 1 {
                to_switch.push((pos, info.target_on));
                info.pending = None;
            } else {
                info.pending = Some(p - 1);
            }
        }
    }
    for (pos, target) in to_switch {
        let id = world.get(pos.0, pos.1, pos.2);
        if blocks::is_repeater(id) {
            let dir = blocks::repeater_dir(id);
            let delay = blocks::repeater_delay(id);
            let new_id = blocks::repeater_id(dir, delay, target);
            // world.set programa el recálculo (cambio de estado interno).
            world.set(pos.0, pos.1, pos.2, new_id);
        }
    }

    // 4) Placas pisadas + mineral encendido al pisarlo.
    update_plates(world, standers, items);
    glow_ore_stepped(world, standers);
    // 4b) Fase 12B: raíles de detector con vagoneta encima.
    update_detectors(world, carts);

    // 5) Recalcular la red si algo la afecta. Las antorchas con historial
    //    de fundición (aunque ya estén estables) TAMBIÉN recalculan cada
    //    tick: así se recuperan cuando la ventana de 100 ticks expira.
    if !world.rs.pending.is_empty() || !world.rs.torch_history.is_empty() {
        recompute_network(world);
    }
}

/// Reconstruye el estado transitorio al CARGAR un mundo guardado
/// (llamado por `World::from_chunks`, mismo patrón que
/// `schedule_all_flowing`). Escanea todo el mundo poblando el conjunto de
/// componentes y revierte lo transitorio que NO se persiste: mineral
/// brillante -> mineral normal, botón presionado -> suelto. Depoisar
/// recalcula la red para que antorchas/cables/repetidores se asenten.
pub fn scan_on_load(world: &mut World) {
    use crate::world::{WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};
    world.rs.updating = true;
    world.rs.components.clear();
    world.rs.buttons.clear();
    world.rs.torch_history.clear();
    world.rs.glow.clear();
    world.rs.repeaters.clear();
    world.rs.plates_pressed.clear();
    world.rs.doors_powered.clear();
    world.rs.trapdoors_powered.clear();
    world.rs.rail_cells.clear();
    world.rs.rails_lit.clear();
    world.rs.carts_on_detector.clear();
    world.rs.tnt_cells.clear();
    world.rs.tnt_powered.clear();
    for z in 0..WORLD_SIZE_Z as i32 {
        for x in 0..WORLD_SIZE_X as i32 {
            for y in 0..WORLD_HEIGHT as i32 {
                let id = world.get(x, y, z);
                if blocks::is_rail(id) {
                    // Fase 12B: los raíles van en su PROPIO conjunto (no
                    // son componentes de redstone; alimentan a los
                    // propulsados y detectan vagonetas).
                    world.rs.rail_cells.insert((x, y, z));
                } else if id == blocks::TNT {
                    world.rs.tnt_cells.insert((x, y, z));
                } else if blocks::is_redstone_component(id)
                    || blocks::is_door(id)
                    // Fase 21B: la trampilla es componente de redstone
                    // (wiki Trapdoor_2011: se abre con redstone). El
                    // portón NO entra (wiki Fence_Gate_2011: «not
                    // affected by redstone»).
                    || blocks::is_trapdoor(id)
                {
                    world.rs.components.insert((x, y, z));
                }
                // Transitorios que no se persisten:
                if id == blocks::GLOWING_REDSTONE_ORE {
                    world.set(x, y, z, blocks::REDSTONE_ORE);
                } else if id == blocks::STONE_BUTTON_DOWN {
                    world.set(x, y, z, blocks::STONE_BUTTON_UP);
                }
            }
        }
    }
    world.rs.updating = false;
    // Asentar la red (antorchas/cables/repetidores/raíles) al cargar.
    recompute_network(world);
}

/// ¿La dirección horizontal que MIRA el jugador (yaw) corresponde a una
/// dirección de repetidor? Convención del juego: yaw=0 mira −Z, yaw+ gira a
/// la derecha; `forward horizontal = (sin yaw, −cos yaw)`. El repetidor se
/// coloca mirando al jugador (la salida apunta hacia donde mira).
pub fn repeater_dir_from_yaw(yaw: f32) -> u8 {
    let fx = yaw.sin();
    let fz = -yaw.cos();
    if fx.abs() > fz.abs() {
        if fx > 0.0 {
            0 // +X
        } else {
            1 // −X
        }
    } else if fz > 0.0 {
        2 // +Z
    } else {
        3 // −Z
    }
}

/// ¿Se puede colocar `place_id` (un componente de redstone) en la celda
/// `target`, habiendo clicado el bloque `clicked`? Reglas por bloque (wiki
/// Redstone Wire/Torch, Lever, Button, Pressure Plates, Wooden Door,
/// Redstone Repeater). `target` es la celda adyacente a la cara clicada.
pub fn can_place(world: &World, target: Pos, clicked: Pos, place_id: u8) -> bool {
    let normal_y = target.1 - clicked.1;
    let clicked_solid = blocks::is_solid(world.get(clicked.0, clicked.1, clicked.2));
    let below_solid = blocks::is_solid(world.get(target.0, target.1 - 1, target.2));
    let target_air = world.get(target.0, target.1, target.2) == blocks::AIR;

    if blocks::is_wire(place_id) {
        // Cable: celda libre + soporte sólido debajo, NO cristal.
        return target_air && wire_support_valid(world.get(target.0, target.1 - 1, target.2));
    }
    if blocks::is_rs_torch(place_id) {
        // Antorcha: como la de carbón — cara superior o lateral de un
        // bloque sólido, nunca del techo (wiki Torch, mismo soporte).
        return normal_y >= 0 && clicked_solid;
    }
    if blocks::is_lever(place_id) {
        // Palanca: cualquier cara sólida (wiki Lever).
        return target_air && clicked_solid;
    }
    if blocks::is_button(place_id) {
        // Botón: SOLO cara lateral (wiki Button).
        return target_air && normal_y == 0 && clicked_solid;
    }
    if place_id == blocks::WOOD_PLATE || place_id == blocks::STONE_PLATE {
        // Placa: sobre un bloque sólido (wiki Pressure Plates).
        return target_air && below_solid;
    }
    if blocks::is_door(place_id) {
        // Puerta: DOS celdas libres + soporte sólido debajo.
        let top = (target.0, target.1 + 1, target.2);
        return target_air
            && world.get(top.0, top.1, top.2) == blocks::AIR
            && below_solid;
    }
    if blocks::is_repeater(place_id) {
        // Repetidor: sobre un bloque sólido (la dirección la da el yaw).
        return target_air && below_solid;
    }
    if blocks::is_rail(place_id) {
        // Fase 12B (wiki Rail): "Rails can be placed on a block" — celda
        // libre con soporte sólido debajo. En pendiente, el raíl superior
        // se apoya en el bloque del nivel alto (misma regla).
        return target_air && below_solid;
    }
    false
}

/// Interacción con clic derecho sobre un componente de redstone (wiki:
/// palanca/botón/puerta se conmutan al clic; el repetidor ajusta su
/// retardo; el mineralbrillante se enciende al clicarlo). Devuelve true si
/// el clic se consumió.
pub fn interact(world: &mut World, pos: Pos) -> bool {
    let id = world.get(pos.0, pos.1, pos.2);
    if blocks::is_lever(id) {
        // Palanca: interruptor ESTABLE (wiki Lever).
        let new_id = if id == blocks::LEVER_OFF {
            blocks::LEVER_ON
        } else {
            blocks::LEVER_OFF
        };
        world.set(pos.0, pos.1, pos.2, new_id);
        schedule(world, pos);
        return true;
    }
    if blocks::is_button(id) {
        if id == blocks::STONE_BUTTON_UP {
            // Botón: pulso de BUTTON_TICKS (wiki Button: "0.9 seconds").
            world.set(pos.0, pos.1, pos.2, blocks::STONE_BUTTON_DOWN);
            world.rs.buttons.insert(pos, blocks::BUTTON_TICKS);
            schedule(world, pos);
        }
        // Ya presionado: el clic no hace nada más.
        return true;
    }
    if blocks::is_door(id) {
        // Puerta: conmutar ABIERTO/CIERRADO (las dos celdas).
        let bottom = if blocks::is_door_bottom(id) {
            pos
        } else {
            (pos.0, pos.1 - 1, pos.2)
        };
        let bid = world.get(bottom.0, bottom.1, bottom.2);
        let currently_open = bid == blocks::WOOD_DOOR_OPEN_BOTTOM;
        set_door(world, bottom, !currently_open);
        schedule(world, bottom);
        return true;
    }
    if blocks::is_trapdoor(id) {
        // Fase 21B (wiki Trapdoor_2011): conmutar ABIERTO/CERRADO. El
        // estado viaja en la VARIANTE (bit open) — el ID no cambia. Se
        // programa la red para que `update_trapdoors` reasiente el BUD
        // (si hay red alimentando, la trampilla vuelve a forzarse
        // abierta en el siguiente tick).
        let variant = world.variant_at(pos.0, pos.1, pos.2);
        world.set_variant(
            pos.0,
            pos.1,
            pos.2,
            blocks::trapdoor_toggle_open(variant),
        );
        schedule(world, pos);
        return true;
    }
    if blocks::is_fence_gate(id) {
        // Fase 21B (wiki Fence_Gate_2011: «only opened by right-clicking
        // ... and are not affected by redstone»): conmutar
        // ABIERTO/CERRADO vía variante — SIN redstone (ni schedule).
        let variant = world.variant_at(pos.0, pos.1, pos.2);
        world.set_variant(
            pos.0,
            pos.1,
            pos.2,
            blocks::fence_gate_toggle_open(variant),
        );
        return true;
    }
    if blocks::is_repeater(id) {
        // Repetidor: clic derecho ajusta el retardo 1->2->3->4->1 (wiki
        // Redstone Repeater: "set its delay from one to four").
        let dir = blocks::repeater_dir(id);
        let delay = blocks::repeater_delay(id);
        let on = blocks::repeater_on(id);
        let new_delay = if delay >= blocks::REPEATER_DELAY_MAX {
            blocks::REPEATER_DELAY_MIN
        } else {
            delay + 1
        };
        let new_id = blocks::repeater_id(dir, new_delay, on);
        world.set(pos.0, pos.1, pos.2, new_id);
        schedule(world, pos);
        return true;
    }
    if id == blocks::REDSTONE_ORE || id == blocks::GLOWING_REDSTONE_ORE {
        // Mineral: clic -> brillo de luz 9 durante 3 s (wiki Redstone Ore).
        world.set(pos.0, pos.1, pos.2, blocks::GLOWING_REDSTONE_ORE);
        world.rs.glow.insert(pos, GLOW_TICKS);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks;
    use macroquad::math::vec3;

    /// Mundo de prueba plano: piedra en y0−1 y aire en la caja
    /// [x0..x0+w) × [y0..y0+h) × [z0..z0+w) (mismo patrón que los tests
    /// de fluidos; escritura cruda + relight al final).
    fn flat_room(x0: i32, y0: i32, z0: i32, w: i32, h: i32) -> World {
        let mut world = World::new(crate::world::WORLD_SEED);
        for x in x0..x0 + w {
            for z in z0..z0 + w {
                for y in y0..y0 + h {
                    world.set_raw(x, y, z, blocks::AIR);
                }
                world.set_raw(x, y0 - 1, z, blocks::STONE);
            }
        }
        world.relight_full();
        world
    }

    /// Wiki Redstone Wire: "Power will only travel through 15 blocks".
    /// Una palanca siembra el cable adyacente a 15 y cada celda resta 1.
    #[test]
    fn wire_decays_over_15_blocks() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::LEVER_ON);
        for k in 0..16 {
            w.set(41 + k, 20, 40, blocks::wire_id(0));
        }
        tick(&mut w, &[], &[], &[]);
        // Cable k (x = 41+k) recibe nivel 15−k.
        assert_eq!(blocks::wire_power(w.get(41, 20, 40)), 15);
        assert_eq!(blocks::wire_power(w.get(48, 20, 40)), 8);
        assert_eq!(blocks::wire_power(w.get(55, 20, 40)), 1);
        // El bloque 16 ya no recibe señal (nivel 0).
        assert_eq!(w.get(56, 20, 40), blocks::wire_id(0));
        assert_eq!(blocks::wire_power(w.get(56, 20, 40)), 0);
    }

    /// Wiki Redstone Torch: la antorcha es un inversor NOT — se apaga con
    /// cualquier fuente adyacente (palanca ON) y al retirarla se enciende.
    #[test]
    fn torch_inverts_with_adjacent_source() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::REDSTONE_TORCH_ON);
        w.set(41, 20, 40, blocks::wire_id(0));
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::REDSTONE_TORCH_ON);
        assert_eq!(blocks::wire_power(w.get(41, 20, 40)), 15);
        // Palanca ON junto a la antorcha -> la invierte (apagada).
        w.set(39, 20, 40, blocks::LEVER_ON);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::REDSTONE_TORCH_OFF);
        assert_eq!(blocks::wire_power(w.get(41, 20, 40)), 0);
        // Se retira la palanca -> la antorcha se reencendé.
        w.set(39, 20, 40, blocks::LEVER_OFF);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::REDSTONE_TORCH_ON);
        assert_eq!(blocks::wire_power(w.get(41, 20, 40)), 15);
    }

    /// Wiki Redstone Repeater: retardo 1-4 ticks + refresco a 15 + diodo.
    #[test]
    fn repeater_delays_refreshes_and_diodes() {
        // Retardo 1: la cuenta atrás aplica el cambio al segundo tick.
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(43, 20, 45, blocks::LEVER_ON);
        w.set(44, 20, 45, blocks::wire_id(0));
        w.set(45, 20, 45, blocks::repeater_id(0, 1, false));
        w.set(46, 20, 45, blocks::wire_id(0));
        w.set(47, 20, 45, blocks::wire_id(0));
        tick(&mut w, &[], &[], &[]);
        assert!(!blocks::repeater_on(w.get(45, 20, 45))); // cuenta atrás
        tick(&mut w, &[], &[], &[]);
        assert!(blocks::repeater_on(w.get(45, 20, 45)));
        // La salida REFRESCA la señal a 15 (no arrastra el nivel de entrada).
        assert_eq!(blocks::wire_power(w.get(46, 20, 45)), 15);
        assert_eq!(blocks::wire_power(w.get(47, 20, 45)), 14);

        // Retardo 4: el cambio llega 4 ticks después de la entrada.
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(43, 20, 45, blocks::LEVER_ON);
        w.set(44, 20, 45, blocks::wire_id(0));
        w.set(45, 20, 45, blocks::repeater_id(0, 4, false));
        w.set(46, 20, 45, blocks::wire_id(0));
        tick(&mut w, &[], &[], &[]); // programa pending=4
        tick(&mut w, &[], &[], &[]);
        assert!(!blocks::repeater_on(w.get(45, 20, 45)));
        assert_eq!(blocks::wire_power(w.get(46, 20, 45)), 0);
        for _ in 0..3 {
            tick(&mut w, &[], &[], &[]);
        }
        assert!(blocks::repeater_on(w.get(45, 20, 45)));
        assert_eq!(blocks::wire_power(w.get(46, 20, 45)), 15);

        // Diodo: la alimentación POR DELANTE (lado de salida) NO entra.
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(45, 20, 45, blocks::repeater_id(0, 1, false));
        w.set(47, 20, 45, blocks::LEVER_ON); // palanca junto al cable frontal
        w.set(46, 20, 45, blocks::wire_id(0)); // cable de salida alimentado
        for _ in 0..3 {
            tick(&mut w, &[], &[], &[]);
        }
        assert!(!blocks::repeater_on(w.get(45, 20, 45)));
    }

    /// Wiki Wooden Door: la redstone fuerza a abrir; al retirar la
    /// alimentación se cierra (comportamiento BUD de 1.0).
    #[test]
    fn door_opens_with_redstone_and_closes_on_removal() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::WOOD_DOOR_CLOSED_BOTTOM);
        w.set(40, 21, 40, blocks::WOOD_DOOR_CLOSED_TOP);
        w.set(39, 20, 40, blocks::LEVER_ON); // palanca junto a la puerta
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::WOOD_DOOR_OPEN_BOTTOM);
        assert_eq!(w.get(40, 21, 40), blocks::WOOD_DOOR_OPEN_TOP);
        // Se retira la alimentación -> la puerta se cierra (BUD).
        w.set(39, 20, 40, blocks::LEVER_OFF);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::WOOD_DOOR_CLOSED_BOTTOM);
        assert_eq!(w.get(40, 21, 40), blocks::WOOD_DOOR_CLOSED_TOP);
    }

    /// Wiki Button: el pulso dura BUTTON_TICKS (18 ticks = 0.9 s) y
    /// después el botón salta solo.
    #[test]
    fn button_pulses_and_releases() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::STONE_BUTTON_UP);
        assert!(interact(&mut w, (40, 20, 40)));
        assert_eq!(w.get(40, 20, 40), blocks::STONE_BUTTON_DOWN);
        for _ in 0..(blocks::BUTTON_TICKS - 1) {
            tick(&mut w, &[], &[], &[]);
            assert_eq!(w.get(40, 20, 40), blocks::STONE_BUTTON_DOWN);
        }
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::STONE_BUTTON_UP);
        // Clic sobre el botón suelto: vuelve a pulsarse.
        assert!(interact(&mut w, (40, 20, 40)));
        assert_eq!(w.get(40, 20, 40), blocks::STONE_BUTTON_DOWN);
    }

    /// Wiki Pressure Plates: la placa de MADERA la activan jugadores,
    /// mobs E ítems tirados; la de PIEDRA solo jugadores y mobs.
    #[test]
    fn plates_respect_the_wiki_entity_rules() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::WOOD_PLATE);
        w.set(42, 20, 40, blocks::STONE_PLATE);
        // Jugador con los pies en la celda de la placa de madera.
        tick(&mut w, &[vec3(40.5, 20.0, 40.5)], &[], &[]);
        assert!(w.rs.plates_pressed.contains(&(40, 20, 40)));
        // Ítems tirados: NO activan la placa de piedra...
        tick(&mut w, &[], &[vec3(42.5, 20.0, 40.5)], &[]);
        assert!(!w.rs.plates_pressed.contains(&(42, 20, 40)));
        // ...pero SÍ la de madera.
        w.set(44, 20, 40, blocks::WOOD_PLATE);
        tick(&mut w, &[], &[vec3(44.5, 20.0, 40.5)], &[]);
        assert!(w.rs.plates_pressed.contains(&(44, 20, 40)));
        // Sin entidades: todas se sueltan.
        tick(&mut w, &[], &[], &[]);
        assert!(w.rs.plates_pressed.is_empty());
    }

    /// Wiki Redstone Torch (fundición): ≥8 conmutaciones en 100 ticks
    /// fuerzan a la antorcha a apagarse; al expirar la ventana se
    /// recupera.
    #[test]
    fn torch_burns_out_and_recovers() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::REDSTONE_TORCH_ON);
        w.set(39, 20, 40, blocks::LEVER_OFF);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::REDSTONE_TORCH_ON);
        // 8 conmutaciones de palanca en 8 ticks (< 100): fundición.
        for i in 0..8 {
            w.set(
                39,
                20,
                40,
                if i % 2 == 0 {
                    blocks::LEVER_ON
                } else {
                    blocks::LEVER_OFF
                },
            );
            tick(&mut w, &[], &[], &[]);
        }
        // Tras la 8a conmutación la antorcha quedó ENCENDIDA con 8
        // cambios en la ventana: el siguiente recálculo la apaga.
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::REDSTONE_TORCH_OFF);
        // Palanca OFF + ventana expirada (> 100 ticks) -> se recupera.
        for _ in 0..110 {
            tick(&mut w, &[], &[], &[]);
        }
        assert_eq!(w.get(40, 20, 40), blocks::REDSTONE_TORCH_ON);
    }

    /// Wiki Redstone Ore: clic y pisar lo encienden (luz 9, 3 s = 60
    /// ticks); al expirar vuelve al mineral normal.
    #[test]
    fn ore_glows_on_click_and_step_and_reverts() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 19, 40, blocks::REDSTONE_ORE);
        // Clic -> brillo.
        assert!(interact(&mut w, (40, 19, 40)));
        assert_eq!(w.get(40, 19, 40), blocks::GLOWING_REDSTONE_ORE);
        for _ in 0..59 {
            tick(&mut w, &[], &[], &[]);
        }
        assert_eq!(w.get(40, 19, 40), blocks::GLOWING_REDSTONE_ORE);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 19, 40), blocks::REDSTONE_ORE);
        // Pisarlo (la celda bajo los pies) también lo enciende.
        w.set(40, 19, 40, blocks::REDSTONE_ORE);
        tick(&mut w, &[vec3(40.5, 20.0, 40.5)], &[], &[]);
        assert_eq!(w.get(40, 19, 40), blocks::GLOWING_REDSTONE_ORE);
    }

    /// Wiki Redstone Wire: el cable sin soporte sólido se rompe y el agua
    /// adyacente lo destruye (sin drop — los drops los decide main.rs).
    #[test]
    fn wire_breaks_without_support_and_water_destroys_it() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::wire_id(0));
        // Se rompe el soporte -> el cable se rompe.
        w.set(40, 19, 40, blocks::AIR);
        assert_eq!(w.get(40, 20, 40), blocks::AIR);
        // Agua adyacente -> el cable se destruye.
        w.set(42, 20, 40, blocks::wire_id(0));
        w.set(41, 20, 40, blocks::water_id(0));
        assert_eq!(w.get(42, 20, 40), blocks::AIR);
    }

    /// Wiki Wooden Door: romper el bloque de debajo rompe la puerta
    /// entera (las dos celdas).
    #[test]
    fn door_breaks_when_support_is_removed() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::WOOD_DOOR_CLOSED_BOTTOM);
        w.set(40, 21, 40, blocks::WOOD_DOOR_CLOSED_TOP);
        w.set(40, 19, 40, blocks::AIR);
        assert_eq!(w.get(40, 20, 40), blocks::AIR);
        assert_eq!(w.get(40, 21, 40), blocks::AIR);
    }

    /// La dirección del repetidor sale del yaw del jugador: yaw=0 mira
    /// −Z (dir 3), yaw+ gira a la derecha (+X = dir 0).
    #[test]
    fn repeater_dir_from_yaw_matches_the_camera_convention() {
        let pi = std::f32::consts::PI;
        assert_eq!(repeater_dir_from_yaw(0.0), 3); // −Z
        assert_eq!(repeater_dir_from_yaw(pi / 2.0), 0); // +X
        assert_eq!(repeater_dir_from_yaw(-pi / 2.0), 1); // −X
        assert_eq!(repeater_dir_from_yaw(pi), 2); // +Z
    }

    /// Reglas de colocación por bloque (wiki Redstone Wire/Torch, Lever,
    /// Button, Pressure Plates, Wooden Door, Redstone Repeater).
    #[test]
    fn can_place_follows_the_wiki_rules() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        // Cable: soporte sólido y NO cristal.
        w.set(40, 19, 40, blocks::GLASS);
        assert!(!can_place(&w, (40, 20, 40), (40, 19, 40), blocks::wire_id(0)));
        assert!(can_place(&w, (45, 20, 45), (45, 19, 45), blocks::wire_id(0)));
        // Botón: SOLO cara lateral.
        w.set(39, 20, 45, blocks::STONE);
        w.set(40, 20, 45, blocks::STONE);
        assert!(can_place(&w, (41, 20, 45), (40, 20, 45), blocks::STONE_BUTTON_UP));
        assert!(!can_place(&w, (40, 21, 45), (40, 20, 45), blocks::STONE_BUTTON_UP));
        // Palanca: cualquier cara sólida.
        assert!(can_place(&w, (46, 20, 46), (46, 19, 46), blocks::LEVER_OFF));
        // Placa: sobre bloque sólido.
        assert!(can_place(&w, (48, 20, 48), (48, 19, 48), blocks::WOOD_PLATE));
        // Puerta: DOS celdas libres + soporte.
        assert!(can_place(
            &w,
            (50, 20, 50),
            (50, 19, 50),
            blocks::WOOD_DOOR_CLOSED_BOTTOM
        ));
        // Repetidor: sobre bloque sólido.
        assert!(can_place(
            &w,
            (52, 20, 52),
            (52, 19, 52),
            blocks::repeater_id(0, 1, false)
        ));
        // Antorcha: cara superior/lateral de sólido, nunca el techo.
        assert!(can_place(
            &w,
            (55, 20, 55),
            (55, 19, 55),
            blocks::REDSTONE_TORCH_OFF
        ));
    }

    /// La palanca se conmuta con el clic (interruptor estable) y el
    /// repetidor ajusta su retardo 1->2->3->4->1 con el clic derecho.
    #[test]
    fn interact_toggles_lever_and_cycles_repeater_delay() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::LEVER_OFF);
        assert!(interact(&mut w, (40, 20, 40)));
        assert_eq!(w.get(40, 20, 40), blocks::LEVER_ON);
        assert!(interact(&mut w, (40, 20, 40)));
        assert_eq!(w.get(40, 20, 40), blocks::LEVER_OFF);
        // Repetidor: el retardo cicla 1->2->3->4->1.
        w.set(42, 20, 42, blocks::repeater_id(0, 1, false));
        for expected in [2, 3, 4, 1] {
            assert!(interact(&mut w, (42, 20, 42)));
            assert_eq!(blocks::repeater_delay(w.get(42, 20, 42)), expected);
        }
        // Bloques que no son componentes: el clic no se consume.
        assert!(!interact(&mut w, (44, 20, 44)));
    }

    /// Fase 21B (wiki Trapdoor_2011): el clic derecho conmuta la
    /// trampilla ABIERTO/CERRADO — el estado viaja en la VARIANTE (bit
    /// open), el ID NO cambia.
    #[test]
    fn fase21b_trapdoor_interact_toggle() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::TRAPDOOR);
        w.set_variant(40, 20, 40, 0); // floor, cerrada.
        assert!(interact(&mut w, (40, 20, 40)));
        assert!(blocks::trapdoor_is_open(w.variant_at(40, 20, 40)));
        assert_eq!(w.get(40, 20, 40), blocks::TRAPDOOR); // ID intacto.
        assert!(interact(&mut w, (40, 20, 40)));
        assert!(!blocks::trapdoor_is_open(w.variant_at(40, 20, 40)));
    }

    /// Fase 21B (wiki Fence_Gate_2011: «only opened by right-clicking
    /// ... and are not affected by redstone»): el clic conmuta el
    /// portón; la redstone NO lo afecta (permanece como lo dejó el
    /// clic).
    #[test]
    fn fase21b_fence_gate_interact_and_no_redstone() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::FENCE_GATE);
        w.set_variant(40, 20, 40, 0); // eje X, cerrado.
        assert!(interact(&mut w, (40, 20, 40)));
        assert!(blocks::fence_gate_is_open(w.variant_at(40, 20, 40)));
        assert_eq!(w.get(40, 20, 40), blocks::FENCE_GATE); // ID intacto.
        // Palanca ON junto al portón CERRADO: la redstone NO lo abre.
        w.set_variant(40, 20, 40, 0); // cerrar de nuevo.
        w.set(39, 20, 40, blocks::LEVER_ON);
        tick(&mut w, &[], &[], &[]);
        assert!(!blocks::fence_gate_is_open(w.variant_at(40, 20, 40)));
        // El portón NO entra en el conjunto de componentes.
        assert!(!w.rs.components.contains(&(40, 20, 40)));
    }

    /// Fase 21B (wiki Trapdoor_2011: «Redstone in its charged state
    /// will cause the trapdoor open ... uncharged ... close it»): la
    /// trampilla se abre con redstone y se cierra al retirarla (BUD 1.0
    /// como las puertas); una abierta MANUALMENTE (sin red) permanece.
    #[test]
    fn fase21b_trapdoor_opens_with_redstone_and_closes_on_removal() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::TRAPDOOR);
        w.set_variant(40, 20, 40, 0); // cerrada.
        w.set(39, 20, 40, blocks::LEVER_ON); // palanca junto a la trampilla.
        tick(&mut w, &[], &[], &[]);
        // Alimentada → abre (forzada por red).
        assert!(blocks::trapdoor_is_open(w.variant_at(40, 20, 40)));
        assert!(w.rs.trapdoors_powered.contains(&(40, 20, 40)));
        // Se retira la alimentación → cierra (BUD).
        w.set(39, 20, 40, blocks::LEVER_OFF);
        tick(&mut w, &[], &[], &[]);
        assert!(!blocks::trapdoor_is_open(w.variant_at(40, 20, 40)));
        assert!(!w.rs.trapdoors_powered.contains(&(40, 20, 40)));
        // Abierta MANUALMENTE (sin red): permanece abierta.
        w.set_variant(40, 20, 40, 0x08);
        tick(&mut w, &[], &[], &[]);
        assert!(blocks::trapdoor_is_open(w.variant_at(40, 20, 40)));
    }

    /// Fase 21B (wiki Trapdoor_2011: «If that block is destroyed, the
    /// trapdoor will break off into a resource»): romper el soporte
    /// rompe la trampilla (el hook la destruye SILENCIOSAMENTE — los
    /// drops los gestiona `do_break` con la herramienta actual).
    #[test]
    fn fase21b_trapdoor_breaks_when_support_removed() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        // Trampilla de suelo (cara 0) sobre la piedra de y=19.
        w.set(40, 20, 40, blocks::TRAPDOOR);
        w.set_variant(40, 20, 40, 0);
        assert!(w.rs.components.contains(&(40, 20, 40)));
        // Se rompe el soporte (40, 19, 40) -> la trampilla cae.
        w.set(40, 19, 40, blocks::AIR);
        assert_eq!(w.get(40, 20, 40), blocks::AIR);
        assert!(!w.rs.components.contains(&(40, 20, 40)));
        assert!(!w.rs.trapdoors_powered.contains(&(40, 20, 40)));
        // La variante se borra sola (world.set(AIR) la limpia).
        // (wall: el soporte LATERAL también la rompe)
        w.set(44, 20, 45, blocks::STONE); // soporte lateral real.
        w.set(45, 20, 45, blocks::TRAPDOOR);
        w.set_variant(45, 20, 45, 3); // cara −X: soporte en (44, 20, 45).
        w.set(44, 20, 45, blocks::AIR); // se rompe el soporte.
        assert_eq!(w.get(45, 20, 45), blocks::AIR);
    }

    #[test]
    fn fase23_tnt_se_enciende_con_redstone() {
        let mut w = flat_room(30, 20, 30, 40, 8);
        w.set(40, 20, 40, blocks::TNT);
        w.set(39, 20, 40, blocks::LEVER_OFF);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::TNT, "sin corriente no se enciende");
        assert!(w.primed_tnt.is_empty());
        // Flanco de subida: la palanca alimenta el TNT adyacente.
        w.set(39, 20, 40, blocks::LEVER_ON);
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.get(40, 20, 40), blocks::AIR);
        assert_eq!(w.primed_tnt.len(), 1, "TNT encendida");
        let t = w.primed_tnt[0];
        assert_eq!(t.fuse, 80);
        assert!((t.x - 40.5).abs() < 1e-3 && (t.y - 20.5).abs() < 1e-3);
        // Un segundo tick con la misma corriente no duplica la entidad.
        tick(&mut w, &[], &[], &[]);
        assert_eq!(w.primed_tnt.len(), 1);
    }

}
