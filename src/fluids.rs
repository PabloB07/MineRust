//! Simulación de fluidos (Fase 11 del roadmap): agua y lava con el
//! algoritmo de la wiki Fluid (época 1.0) + las reglas de mezcla de las
//! wikis Water/Lava.
//!
//! Wiki: [Fluid], [Water], [Lava], [Bucket], [Obsidian]
//! (`.wiki_research/*_2011.wiki`, revisiones de noviembre de 2011).
//!
//! # Modelo
//!
//! - **Niveles** (wiki Fluid §Fluid level): la fuente tiene nivel 0; el
//!   nivel máximo es 7 para el agua y 3 para la lava. El nivel viaja
//!   codificado en el ID del bloque (ver `blocks::water_id`/`lava_id`),
//!   fiel a los data values 8..=11 de 1.0 pero con la información del
//!   nivel dentro del ID (así el guardado no necesita arrays extra).
//! - **Autómata celular dirigido por eventos** (wiki Fluid §Fluid block
//!   update times): el estado de una celda fluida solo se recalcula en
//!   tres momentos: al crearse, si cambia el estado de una de sus 6
//!   vecinas, o si cambia su propio nivel. NO hay escaneo global por
//!   tick: los océanos generados (fuentes) son estables y solo se
//!   programan celdas concretas (`World::fluid_pending`).
//! - **Retardo por tipo** (wiki Fluid §Falling fluid: "This happens
//!   faster for water than for lava"; wiki Lava: "Lava flows far more
//!   slowly than Water"): el agua se recalcula en el tick siguiente
//!   (retardo 0); la lava espera 20 ticks (1 s) por paso.
//!
//! # Actualización de una celda (wiki Fluid §Fluid block update process)
//!
//! 1. **Flujo entrante** (solo celdas en flujo, nivel >= 1; las fuentes
//!    no se ven afectadas): si hay el mismo fluido encima -> nivel 1;
//!    si no, el nivel pasa a ser 1 más que el mínimo de las 4 vecinas
//!    horizontales del mismo fluido; si no hay vecinas del mismo fluido
//!    o el nivel resultante supera el máximo -> la celda se SECA (aire).
//! 2. **Creación de fuente** (wiki Fluid §Source creation; solo AGUA en
//!    1.0: wiki Lava — "As of Minecraft 1.0 lava sources can no longer
//!    be duplicated"): 2 fuentes opuestas al mismo nivel horizontal +
//!    bloque sólido opaco debajo -> la celda se vuelve fuente.
//! 3. **Mezcla** (wiki Lava §Flowing + wiki Fluid §Mixing): ver abajo.
//! 4. **Fluido cayendo** (wiki Fluid §Falling fluid): aire debajo -> se
//!    crea el mismo fluido debajo con nivel 1.
//! 5. **Flujo saliente** (wiki Fluid §outward flow): solo si el nivel es
//!    < máximo; se busca la caída más cercana escaneando 5 bloques en
//!    cada dirección horizontal (los fluidos cuentan como aire); las
//!    direcciones empatadas con la mínima que tengan aire reciben el
//!    fluido con nivel actual + 1. Esto reproduce: el agua se propaga 7
//!    tiles en llano ("Water will travel a distance of 7 tiles"), fluye
//!    hacia agujeros cercanos ("If there is a hole six or less blocks
//!    away, the water will tend to flow in that direction") y la rarita
//!    de la lava ("lava will flow towards a drop that it cannot reach").
//!
//! # Mezcla de fluidos (wiki Lava §Flowing, lista de interacciones de la
//! época 1.0)
//!
//! - El agua que toca una FUENTE de lava (en cualquier dirección) -> la
//!   fuente se vuelve OBSIDIANA ("If water flows into a lava spring then
//!   Obsidian is created"; "If vertically falling water touches still
//!   lava on any side Obsidian is created").
//! - Lava en flujo sobre agua (parada o en flujo) -> el agua se vuelve
//!   PIEDRA ("if lava flows on top of still or running water, it creates
//!   stone"; "If lava flows vertically into water, stone is created").
//! - Lava en flujo en horizontal hacia agua -> el agua se vuelve
//!   ADOQUINES ("If lava flows horizontally into water, cobblestone is
//!   created").
//! - Agua enfluando verticalmente hacia lava en flujo -> la lava se
//!   vuelve ADOQUINES ("If water flows vertically into lava, cobblestone
//!   ... may result").
//! - Agua en horizontal hacia lava en flujo -> NADA (solo siseo: "If
//!   water flows horizontally into lava, a hiss and puff of smoke occur
//!   but nothing changes").
//! - La lava en flujo DESTRUYE las antorchas a su paso (wiki Lava:
//!   "Lava which is flowing will destroy the following in its path:
//!   ... both types of torches"; del juego 1.0 solo existen antorchas).
//!
//! Las reglas son consistentes en ambas direcciones: la celda de agua y
//! la de lava que las comparten convergen al mismo resultado sea cual
//! sea el orden de procesamiento (ver los casos en los tests).

use crate::blocks::*;
use crate::world::World;

/// Retardo (ticks de juego) antes de recalcular una celda de AGUA
/// programada: 0 = lista en el tick siguiente (el agua es rápida).
pub const WATER_DELAY: u32 = 0;
/// Retardo de la LAVA: 20 ticks (1 s) por paso — "Lava flows far more
/// slowly than Water" (wiki Lava).
pub const LAVA_DELAY: u32 = 20;
/// Distancia máxima del escaneo de caídas (wiki Fluid: "only scan 5
/// blocks distance").
pub const SCAN_MAX: i32 = 5;
/// Valor de "sin caída" para el escaneo.
pub const NO_FALL: i32 = 99;

/// Las 4 direcciones horizontales (X y Z).
const H_DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
/// Las 6 direcciones (para programar vecinas y mezclar).
const ALL_DIRS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Programa una celda fluida para su próximo recálculo (si es fluido).
/// El tick de lista = `world.fluid_tick` + retardo del tipo de fluido.
/// Si ya estaba programada con una lista anterior, se conserva la más
/// temprana (no se aplaza).
pub fn schedule(world: &mut World, x: i32, y: i32, z: i32) {
    let id = world.get(x, y, z);
    if !is_fluid(id) {
        return;
    }
    let delay = if is_water(id) { WATER_DELAY } else { LAVA_DELAY };
    let ready = world.fluid_tick.wrapping_add(delay);
    world
        .fluid_pending
        .entry((x, y, z))
        .and_modify(|r| {
            if ready < *r {
                *r = ready;
            }
        })
        .or_insert(ready);
}

/// Programa la celda `(x,y,z)` y sus 6 vecinas si son fluidas. Se llama
/// en cada edición de bloque (wiki Fluid: un cambio de estado vecino
/// dispara la actualización).
pub fn schedule_around(world: &mut World, x: i32, y: i32, z: i32) {
    schedule(world, x, y, z);
    for &(dx, dy, dz) in &ALL_DIRS {
        schedule(world, x + dx, y + dy, z + dz);
    }
}

/// Avanza un tick de la simulación y procesa las celdas pendientes
/// listas (orden determinista: BTreeMap por coordenadas).
pub fn tick(world: &mut World) {
    world.fluid_tick = world.fluid_tick.wrapping_add(1);
    // Recoger las celdas listas (retirándolas de la pendiente).
    let mut due: Vec<(i32, i32, i32)> = Vec::new();
    world.fluid_pending.retain(|&pos, ready| {
        if *ready <= world.fluid_tick {
            due.push(pos);
            false
        } else {
            true
        }
    });
    // Las celdas nuevas programadas DURANTE el procesamiento se quedan
    // para el tick siguiente (sin bucles dentro de un mismo tick).
    for (x, y, z) in due {
        update_cell(world, x, y, z);
    }
}

/// Recalcula el estado de la celda fluida en `(x,y,z)` (wiki Fluid
/// §Fluid block update process). Si la celda ya no es fluida (obsoleta),
/// no hace nada.
pub fn update_cell(world: &mut World, x: i32, y: i32, z: i32) {
    let id = world.get(x, y, z);
    if !is_fluid(id) {
        return; // obsoleta: se seca/fusionó desde la programación.
    }
    let water = is_water(id);
    let level = fluid_level(id);
    let max = if water { WATER_MAX_LEVEL } else { LAVA_MAX_LEVEL };

    // --- 1. Flujo entrante (wiki Fluid): solo celdas en flujo; las
    // fuentes (nivel 0) NO se ven afectadas. ---
    if level >= 1 {
        let above = world.get(x, y + 1, z);
        let target: Option<u8> = if same_fluid(above, id) {
            // Mismo fluido encima: nivel 1 (flujo cayendo; el contador se
            // reinicia al aterrizar en un nivel más bajo — wiki Water).
            Some(1)
        } else {
            // 1 más que la vecina horizontal del mismo fluido con nivel
            // mínimo; sin vecinas del mismo fluido -> se seca.
            let mut min: Option<u8> = None;
            for &(dx, dz) in &H_DIRS {
                let n = world.get(x + dx, y, z + dz);
                if same_fluid(n, id) {
                    let l = fluid_level(n);
                    min = Some(min.map_or(l, |m: u8| m.min(l)));
                }
            }
            min.map(|m| m.saturating_add(1))
        };
        match target {
            None => {
                // Sin suministro: la celda se seca (wiki Water: "When a
                // spring is destroyed, all flowing water created from it
                // will slowly dry up"). `set` programa las vecinas -> la
                // secuencia se seca en cascada.
                world.set(x, y, z, AIR);
                return;
            }
            Some(t) if t > max => {
                // Nivel por encima del máximo: se seca (wiki Fluid: "If
                // level is increased past the max level, replace fluid
                // block with air block").
                world.set(x, y, z, AIR);
                return;
            }
            Some(t) => {
                // "Level cannot be decreased below 1".
                let new_level = t.max(1);
                if new_level != level {
                    world.set(x, y, z, fluid_id(water, new_level));
                }
            }
        }
    }

    // --- 2. Creación de fuente (wiki Fluid §Source creation). Solo el
    // AGUA en 1.0 (wiki Lava: "As of Minecraft 1.0 lava sources can no
    // longer be duplicated"): 2 fuentes opuestas al mismo nivel +
    // sólido opaco debajo. ---
    let mut id = world.get(x, y, z);
    if !is_fluid(id) {
        return; // la mezcla o el flujo entrante ya la transformó.
    }
    if level >= 1 && is_water(id) {
        let below = world.get(x, y - 1, z);
        if is_solid(below) && is_opaque(below) {
            let src = water_id(0);
            let ew = world.get(x - 1, y, z) == src && world.get(x + 1, y, z) == src;
            let ns = world.get(x, y, z - 1) == src && world.get(x, y, z + 1) == src;
            if ew || ns {
                world.set(x, y, z, src);
            }
        }
    }

    // --- 3. Mezcla con el otro fluido (wiki Lava/Water/Fluid). ---
    if mixing(world, x, y, z) {
        return; // esta celda dejó de ser el fluido original.
    }
    id = world.get(x, y, z);
    if !is_fluid(id) {
        return;
    }

    // --- 4. Fluido cayendo (wiki Fluid §Falling fluid): aire debajo ->
    // el mismo fluido debajo con nivel 1. ---
    let water = is_water(id);
    if world.get(x, y - 1, z) == AIR {
        world.set(x, y - 1, z, fluid_id(water, 1));
        // `set` programa la celda inferior y sus vecinas.
    }

    // --- 5. Flujo saliente (wiki Fluid): solo nivel < máximo y desde
    // celdas APOYADAS (sólido debajo). Wiki Water: "falling water that
    // has landed on a solid block will always flow in at least one
    // direction unless restricted" — el agua en caída libre (aún sin
    // aterrizar) NO se propaga en horizontal: las columnas de cascada
    // son columnas. Con "sólido debajo" se cubre además el caso de una
    // fuente colocada en el aire: solo cae, no flota. ---
    let id = world.get(x, y, z);
    if !is_fluid(id) {
        return;
    }
    let level = fluid_level(id);
    let max = if is_water(id) { WATER_MAX_LEVEL } else { LAVA_MAX_LEVEL };
    let supported = is_solid(world.get(x, y - 1, z));
    if level < max && supported {
        outward_flow(world, x, y, z, id, level);
    }
}

/// Mezcla de fluidos alrededor de la celda `(x,y,z)` (reglas de la wiki
/// Lava §Flowing, lista de interacciones de la época 1.0; ver la docs del
/// módulo). Devuelve true si ESTA celda dejó de ser un fluido.
fn mixing(world: &mut World, x: i32, y: i32, z: i32) -> bool {
    let id = world.get(x, y, z);
    if is_water(id) {
        // Celda de AGUA: mira las vecinas de LAVA en horizontal y debajo
        // (NO arriba: eso es dominio de "lava cae sobre agua" -> piedra,
        // decidido desde la celda de lava).
        for &(dx, dy, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
            let n = world.get(x + dx, y + dy, z + dz);
            if !is_lava(n) {
                continue;
            }
            if fluid_level(n) == 0 {
                // Agua tocando una fuente de lava -> OBSIDIANA (wiki Lava:
                // "If water flows into a lava spring then Obsidian is
                // created"; la fuente se destruye).
                world.set(x + dx, y + dy, z + dz, OBSIDIAN);
            } else if dy == -1 {
                // Agua fluyendo verticalmente hacia lava en flujo ->
                // ADOQUINES (wiki Lava: "If water flows vertically into
                // lava, cobblestone ... may result").
                world.set(x + dx, y + dy, z + dz, COBBLESTONE);
            }
            // Lava en flujo en horizontal/encima -> NADA (siseo; wiki:
            // "a hiss and puff of smoke occur but nothing changes").
        }
        return false;
    }
    // Celda de LAVA.
    let is_source = fluid_level(id) == 0;
    for &(dx, dy, dz) in &ALL_DIRS {
        let n = world.get(x + dx, y + dy, z + dz);
        if !is_water(n) {
            continue;
        }
        if is_source {
            // Fuente de lava tocada por agua (menos debajo): la fuente se
            // vuelve OBSIDIANA. Debajo de una fuente de lava con agua:
            // la fuente también se vuelve obsidiana (el agua "toca" la
            // fuente en cualquier cara).
            world.set(x, y, z, OBSIDIAN);
            return true;
        }
        if dy == -1 {
            // Lava en flujo sobre agua -> PIEDRA (wiki Lava: "if lava
            // flows on top of still or running water, it creates stone").
            world.set(x + dx, y + dy, z + dz, STONE);
        } else if dy == 0 {
            // Lava en flujo en horizontal hacia agua -> el agua se vuelve
            // ADOQUINES (wiki Lava: "If lava flows horizontally into
            // water, cobblestone is created").
            world.set(x + dx, y + dy, z + dz, COBBLESTONE);
        }
        // dy == 1 (agua encima de lava en flujo): nada.
    }
    false
}

/// Distancia a la caída más cercana en una dirección horizontal: escaneo
/// de [`SCAN_MAX`] bloques (wiki Fluid: "Determine the shortest distance
/// to a fall, but only scan 5 blocks distance"). Un sólido bloquea el
/// escaneo; los fluidos cuentan como aire ("When determining the shortest
/// distance to a drop, other fluid blocks are assumed to be equal to
/// air"). Hay caída en el paso i si la celda DEBAJO del paso i está
/// abierta (aire o fluido).
fn scan_fall(world: &World, x: i32, y: i32, z: i32, dx: i32, dz: i32) -> i32 {
    for i in 1..=SCAN_MAX {
        let cx = x + dx * i;
        let cz = z + dz * i;
        let b = world.get(cx, y, cz);
        if is_portal(b) {
            // Fase 13B (wiki Nether Portal): la celda de portal DETIENE
            // el escaneo — el líquido que la alcanza la destruye
            // (outward_flow le escribe encima) y ocupa esa celda
            // ("deactivated if water or lava flows through the frame").
            return i;
        }
        if !is_air(b) && !is_fluid(b) {
            return NO_FALL; // sólido: bloquea la vista.
        }
        let below = world.get(cx, y - 1, cz);
        if is_air(below) || is_fluid(below) {
            return i;
        }
    }
    NO_FALL
}

/// Flujo saliente (wiki Fluid §outward flow): solo para nivel < máximo.
/// Se escanean las 4 direcciones para encontrar la caída más cercana; las
/// direcciones EMPATADAS con la mínima (o las 4 si ninguna tiene caída)
/// que tengan una celda de aire reciben el fluido con nivel actual + 1.
fn outward_flow(world: &mut World, x: i32, y: i32, z: i32, id: u8, level: u8) {
    let water = is_water(id);
    let mut dists = [NO_FALL; 4];
    let mut best = NO_FALL;
    for (i, &(dx, dz)) in H_DIRS.iter().enumerate() {
        dists[i] = scan_fall(world, x, y, z, dx, dz);
        if dists[i] < best {
            best = dists[i];
        }
    }
    for (i, &(dx, dz)) in H_DIRS.iter().enumerate() {
        if dists[i] != best {
            continue; // dirección no empatada con la caída más cercana.
        }
        let nx = x + dx;
        let nz = z + dz;
        let n = world.get(nx, y, nz);
        if n == AIR {
            world.set(nx, y, nz, fluid_id(water, level + 1));
        } else if is_portal(n) {
            // Fase 13B (wiki Nether Portal + Trivia): "pour a bucket of
            // water or lava next to the portal, so that the liquid flows
            // into it" — el fluido APAGA el portal entero (clúster
            // conectado) y ocupa la celda.
            crate::portal::deactivate_at(world, nx, y, nz);
            world.set(nx, y, nz, fluid_id(water, level + 1));
        } else if water && is_rail(n) {
            // wiki Rail (Fase 12B): "If water flows against a track, it
            // will remove it and drop the track as a resource, similar to
            // Torches". El drop lo materializa main.rs al drenar
            // `World.fluid_rail_drops` (el tick de fluidos no tiene
            // DropManager).
            world.set(nx, y, nz, AIR);
            world.fluid_rail_drops.push((nx, y, nz));
        } else if !water && (n == TORCH || is_rail(n)) {
            // wiki Lava: la lava en flujo DESTRUYE las antorchas a su paso
            // ("Lava which is flowing will destroy the following in its
            // path: ... both types of torches"). Wiki Rail: "Lava will
            // also remove tracks, but the resource will nearly always also
            // be destroyed by falling into the lava" -> sin drop (como la
            // antorcha).
            world.set(nx, y, nz, AIR);
            world.set(nx, y, nz, fluid_id(water, level + 1));
        }
        // "cannot spread on top of another Water block" (wiki Water): el
        // flujo solo entra en celdas de AIRE; el agua sobre agua no se
        // propaga.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mundo de prueba plano: piedra de y=0..=20 con una sala de aire en
    /// la caja [x0..x0+w) × [y0..y0+h) × [z0..z0+w), escritura cruda y
    /// relight al final (patrón de los tests de luz).
    fn flat_room(x0: i32, y0: i32, z0: i32, w: i32, h: i32) -> World {
        let mut world = World::new(crate::world::WORLD_SEED);
        for x in x0..x0 + w {
            for z in z0..z0 + w {
                for y in y0..y0 + h {
                    world.set_raw(x, y, z, AIR);
                }
                // suelo sólido bajo la sala
                world.set_raw(x, y0 - 1, z, STONE);
            }
        }
        world.relight_full();
        world
    }

    #[test]
    fn water_spreads_7_tiles_from_source_on_flat_ground() {
        // Wiki Water: "Water will travel a distance of 7 tiles".
        let mut w = flat_room(40, 30, 40, 24, 6);
        // Fuente en el centro de la sala plana.
        let (cx, cy, cz) = (50, 30, 50);
        w.set(cx, cy, cz, water_id(0));
        // Programar la fuente y tickuar hasta la estabilidad.
        schedule_around(&mut w, cx, cy, cz);
        for _ in 0..40 {
            w.tick_fluids();
        }
        // A lo largo de los 4 ejes: agua hasta 7 bloques (niveles 1..=7).
        for &(dx, _, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
            for i in 1..=7u8 {
                let id = w.get(cx + dx * i as i32, cy, cz + dz * i as i32);
                assert_eq!(
                    id,
                    water_id(i),
                    "esperaba agua nivel {} en (+{}i, +{}k)",
                    i, dx, dz
                );
            }
            // El bloque 8: aire (el agua no pasa de 7 tiles).
            let id = w.get(cx + dx * 8, cy, cz + dz * 8);
            assert_eq!(id, AIR, "el agua no debe pasar de 7 tiles");
        }
    }

    #[test]
    fn water_dries_when_source_removed() {
        // Wiki Water: "When a spring is destroyed, all flowing water
        // created from it will slowly dry up".
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cx, cy, cz) = (50, 30, 50);
        w.set(cx, cy, cz, water_id(0));
        schedule_around(&mut w, cx, cy, cz);
        for _ in 0..40 {
            w.tick_fluids();
        }
        assert_eq!(w.get(cx + 1, cy, cz), water_id(1));
        // Romper la fuente: el flujo debe secarse en cascada.
        w.set(cx, cy, cz, AIR);
        for _ in 0..80 {
            w.tick_fluids();
        }
        for i in 1..=7 {
            assert_eq!(
                w.get(cx + i, cy, cz),
                AIR,
                "el flujo debe secarse al quitar la fuente (bloque {})",
                i
            );
        }
    }

    #[test]
    fn water_falls_and_resets_level() {
        // Wiki Water: el contador se reinicia al caer ("counter resetting
        // every time it lands on a lower level"): la columna de caída es
        // nivel 1 y al aterrizar (sólido debajo) se propaga en horizontal.
        let mut w = flat_room(40, 24, 40, 24, 12);
        // Sala alta: y=24..35; suelo en y=23. Fuente en y=30 (en el aire:
        // solo cae, no flota).
        let (cx, cz) = (50, 50);
        w.set(cx, 30, cz, water_id(0));
        schedule_around(&mut w, cx, 30, cz);
        for _ in 0..120 {
            w.tick_fluids();
        }
        // Columna de caída: nivel 1 desde y=29 hasta el suelo (y=24).
        for y in 24..30 {
            let id = w.get(cx, y, cz);
            assert!(
                is_water(id) && fluid_level(id) == 1,
                "columna en y={}: {} (nivel {})",
                y,
                crate::blocks::name(id),
                fluid_level(id)
            );
        }
        // En el suelo (y=24): se propaga horizontalmente desde nivel 1.
        assert_eq!(w.get(cx + 1, 24, cz), water_id(2));
        assert_eq!(w.get(cx - 1, 24, cz), water_id(2));
        // La fuente NO creó agua flotando a su alrededor (y=30, lados).
        assert_eq!(w.get(cx + 1, 30, cz), AIR);
        assert_eq!(w.get(cx, 30, cz + 1), AIR);
    }

    #[test]
    fn lava_spreads_3_tiles() {
        // Wiki Lava: "lava travels 3 blocks in any direction" (Overworld).
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cx, cy, cz) = (50, 30, 50);
        w.set(cx, cy, cz, lava_id(0));
        schedule_around(&mut w, cx, cy, cz);
        // La lava tarda 20 ticks por paso: tickuar mucho.
        for _ in 0..200 {
            w.tick_fluids();
        }
        for &(dx, _, dz) in &[(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
            for i in 1..=3u8 {
                let id = w.get(cx + dx * i as i32, cy, cz + dz * i as i32);
                assert_eq!(id, lava_id(i), "lava nivel {} en (+{}i,+{}k)", i, dx, dz);
            }
            let id = w.get(cx + dx * 4, cy, cz + dz * 4);
            assert_eq!(id, AIR, "la lava no pasa de 3 bloques");
        }
    }

    #[test]
    fn water_plus_lava_source_makes_obsidian() {
        // Wiki Lava: "If water flows into a lava spring then Obsidian is
        // created" — el agua FUENTE adyacente a una fuente de lava la
        // convierte en obsidiana (la granja de obsidiana clásica). Una
        // celda de agua SUelta sin suministro se secaría antes (paso 1 del
        // algoritmo), así que el escenario real lleva una fuente de agua.
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cx, cy, cz) = (50, 30, 50);
        w.set(cx, cy, cz, lava_id(0));
        w.set(cx + 1, cy, cz, water_id(0));
        for _ in 0..40 {
            w.tick_fluids();
        }
        assert_eq!(w.get(cx, cy, cz), OBSIDIAN, "lava fuente -> obsidiana");
        // El agua sobrevive.
        assert!(is_water(w.get(cx + 1, cy, cz)));
    }

    #[test]
    fn lava_flowing_into_water_makes_cobblestone() {
        // Wiki Lava: "If lava flows horizontally into water, cobblestone
        // is created". En un plano, el AGUA (rápido, 7 tiles) siempre
        // alcanza primero a la lava y la convierte en obsidiana; el
        // escenario de adoquines es una lava que AVANZA hacia un agua que
        // aún no la ha tocado: fuente de agua a 10 bloques (el agua llega
        // hasta 7), fuente de lava al otro lado (la lava fluye 3, pero
        // 1 bloque por segundo). La lava en flujo toca al agua en flujo
        // -> el agua se vuelve adoquines.
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cy, cz) = (30, 50);
        // Fuentes bien dentro de la sala (el escaneo de caídas de 5
        // bloques no debe tocar el terreno natural exterior).
        w.set(46, cy, cz, water_id(0)); // agua: cubre 47..=53
        w.set(56, cy, cz, lava_id(0)); // lava: fluye hacia 55, 54...
        for _ in 0..140 {
            w.tick_fluids();
        }
        // El agua en flujo (nivel 7 en x=53) fue convertida en adoquines
        // por la lava en flujo (x=54) que llegó hasta ella.
        let mid = w.get(53, cy, cz);
        assert_eq!(mid, COBBLESTONE, "lava en horizontal -> cobblestone");
        // La fuente de lava sobrevivió (el agua nunca la alcanzó).
        assert_eq!(w.get(56, cy, cz), lava_id(0));
    }

    #[test]
    fn lava_falling_on_water_makes_stone() {
        // Wiki Lava: "if lava flows on top of still or running water, it
        // creates stone" / "If lava flows vertically into water, stone is
        // created". La lava cae desde lo alto (fuente en y=35) sobre el
        // agua parada en y=30 (sobre un pedestal de piedra para que no
        // caiga ella también).
        let mut w = flat_room(40, 24, 40, 24, 12);
        let (cx, cz) = (50, 50);
        w.set(cx, 29, cz, STONE); // pedestal
        w.set(cx, 30, cz, water_id(0)); // agua parada
        w.set(cx, 35, cz, lava_id(0)); // fuente de lava en lo alto
        for _ in 0..160 {
            w.tick_fluids();
        }
        assert_eq!(w.get(cx, 30, cz), STONE, "lava cae sobre agua -> piedra");
    }

    #[test]
    fn water_source_creation_two_sources() {
        // Wiki Water §Infinite Spring Duplication: dos fuentes opuestas
        // + suelo sólido -> la celda central se vuelve fuente.
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cx, cy, cz) = (50, 30, 50);
        w.set(cx - 1, cy, cz, water_id(0));
        w.set(cx + 1, cy, cz, water_id(0));
        // El centro empieza con agua en flujo (nivel 1).
        w.set(cx, cy, cz, water_id(1));
        schedule_around(&mut w, cx, cy, cz);
        for _ in 0..10 {
            w.tick_fluids();
        }
        assert_eq!(w.get(cx, cy, cz), water_id(0), "centro -> fuente");
    }

    #[test]
    fn lava_does_not_duplicate_in_1_0() {
        // Wiki Lava: "As of Minecraft 1.0 lava sources can no longer be
        // duplicated": 4 fuentes en cruz NO crean una fuente central.
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cx, cy, cz) = (50, 30, 50);
        for &(dx, dz) in &[(1, 0), (-1, 0), (0, 1), (0, -1)] {
            w.set(cx + dx, cy, cz + dz, lava_id(0));
        }
        w.set(cx, cy, cz, lava_id(1));
        schedule_around(&mut w, cx, cy, cz);
        for _ in 0..40 {
            w.tick_fluids();
        }
        // La celda central sigue en flujo (nivel 1), nunca fuente.
        assert_eq!(w.get(cx, cy, cz), lava_id(1));
    }

    #[test]
    fn bucket_collects_only_sources() {
        // Wiki Bucket: "only water spring/source blocks can be collected,
        // not shallow flowing water".
        let mut w = flat_room(40, 30, 40, 24, 6);
        let (cx, cy, cz) = (50, 30, 50);
        w.set(cx, cy, cz, water_id(0));
        w.set(cx + 1, cy, cz, water_id(3));
        assert_eq!(fluid_level(w.get(cx, cy, cz)), 0);
        assert_eq!(fluid_level(w.get(cx + 1, cy, cz)), 3);
        // (La lógica de cubo vive en main::use_bucket; aquí se verifica
        // la precondición: nivel 0 = fuente.)
    }

    #[test]
    fn ocean_sources_are_stable_without_scheduling() {
        // Wiki Fluid: "Still Water never updates" — el mar generado no
        // se desestabiliza solo.
        let w = World::new(crate::world::WORLD_SEED);
        // El mar tiene fuentes de agua generadas.
        let mut sources = 0;
        'outer: for x in 0..crate::world::WORLD_SIZE_X as i32 {
            for z in 0..crate::world::WORLD_SIZE_Z as i32 {
                for y in (0..crate::world::SEA_LEVEL + 1).rev() {
                    if w.get(x, y, z) == water_id(0) {
                        sources += 1;
                        if sources > 500 {
                            break 'outer;
                        }
                    }
                }
            }
        }
        assert!(sources > 500, "el mundo generado debe tener océanos");
        // Nada pendiente al generar (la generación usa set_raw).
        assert!(w.fluid_pending.is_empty());
    }
}