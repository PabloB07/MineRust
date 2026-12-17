//! Fuego (Fase 13A).
//!
//! Wiki: [Fire], [Flint and Steel] y [Gravel]
//! (`.wiki_research/*_2011.wiki`, revisiones de noviembre de 2011).
//!
//! - El fuego se coloca con Flint and Steel sobre la CARA SUPERIOR de un
//!   bloque sólido opaco o sobre el LADO de un bloque inflamable (wiki
//!   Flint and Steel); la colocación vive en `main::use_flint_and_steel`.
//! - "When placed, fire will burn for a short, and randomly determined
//!   period of time. If nothing flammable is adjacent to it, the flames
//!   will not spread, and will die out." — cada celda de fuego tiene una
//!   vida aleatoria CORTA y determinista por posición ([`initial_life`],
//!   en `[LIFE_MIN, LIFE_MAX)` segundos).
//! - Propagación (wiki Fire): "a fire block can turn any air block into
//!   fire that is adjacent to a flammable block and up to one block
//!   downwards, one block sideways (including diagonals), and four blocks
//!   upwards". Los bloques inflamables son Wood/Logs/Leaves/Vines/Wool/
//!   Bookcase (`blocks::flammable`; enredaderas y bookcase no existen en
//!   este clon). Al arder, el bloque inflamable se CONVIERTE en fuego
//!   ("slowly causing all the blocks it can reach to burn away").
//! - Extinción (wiki Fire): "Placing Water, sand, and gravel will also
//!   extinguish fire" (agua en las 6 vecindades; arena/grava encima) y
//!   "Punching … will extinguish the fire" (romper la celda de fuego —
//!   dureza 0, sin drops; la ruta de rotura vive en `main::do_break`).
//! - Daño (wiki Fire): "any mobs and players will be lit on fire … they
//!   will slowly lose life at a rate of 1/2 heart per second" = 1 HP/s.
//!   El daño lo aplica el sistema de `burning` YA existente (player.rs:
//!   1 HP/s mientras `burning > 0`; mobs.rs: `burn_timer`); el fuego solo
//!   RENUEVA la llama al contacto.
//! - La luz (wiki Fire: "Fire produces 15 units of light") vive en
//!   `blocks::light_emission`.
//!
//! DISEÑO DETERMINISTA (autotests reproducibles): en vez de RNG, la
//! combustión y la propagación se disparan al CRUZAR umbrales de la vida
//! restante (`FUEL_THRESHOLDS` / `SPREAD_THRESHOLDS`, fracciones de la
//! vida inicial determinista por posición). La elección de la celda de
//! propagación usa un hash de (posición, tick de fuego).
//!
//! SIMPLIFICACIONES DOCUMENTADAS:
//! - El fuego NO persiste entre guardado/carga: su vida no se serializa
//!   y `World::from_chunks` apaga los voxels FIRE guardados.
//! - Las hojas arden "slightly faster" que la madera (wiki Fire): se
//!   omite la diferencia de velocidad.
//! - TNT expuesto al fuego detonaría (wiki Fire): no existe TNT en el
//!   juego.

use macroquad::math::{vec3, Vec3};

use crate::blocks;
use crate::mobs::MobManager;
use crate::player::Player;
use crate::world::World;

/// Periodo de la simulación de fuego (ms): 4 ticks por segundo.
pub const TICK_MS: u32 = 250;
/// `dt` de un tick de fuego (s).
pub const TICK_DT: f32 = 0.25;

/// Vida inicial de una celda de fuego: aleatoria pero DETERMINISTA por
/// posición (wiki Fire: "burn for a short, and randomly determined
/// period of time"). Rango [1.0, 3.0) segundos.
pub const LIFE_MIN: f32 = 1.0;
pub const LIFE_MAX: f32 = 3.0;

/// Fracciones de la vida inicial al cruzar las cuales el fuego CONSUME un
/// bloque inflamable adyacente ("slowly causing all the blocks it can
/// reach to burn away").
const FUEL_THRESHOLDS: [f32; 3] = [0.75, 0.45, 0.15];
/// Fracciones de la vida inicial al cruzar las cuales el fuego INTENTA
/// propagarse a una celda de aire válida.
const SPREAD_THRESHOLDS: [f32; 2] = [0.60, 0.30];

/// Las 6 vecindades en orden FIJO (determinismo).
const DIRS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Hash mezclador (FNV-1a variantes) para vidas/elecciones deterministas.
fn mix(mut h: u64, v: u64) -> u64 {
    h ^= v;
    h = h.wrapping_mul(0x9E3779B97F4A7C15);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58476D1CE4E5B9);
    h ^= h >> 32;
    h
}

/// Vida inicial determinista de la celda (x, y, z), en
/// `[LIFE_MIN, LIFE_MAX)` segundos.
pub fn initial_life(x: i32, y: i32, z: i32) -> f32 {
    let mut h = 0x9E3779B97F4A7C15u64;
    h = mix(h, x as u64 ^ 0xA5A5_1234_5678_9ABC);
    h = mix(h, (y as u64) << 20);
    h = mix(h, (z as u64) << 40);
    let t = (h % 10_000) as f32 / 10_000.0;
    LIFE_MIN + t * (LIFE_MAX - LIFE_MIN)
}

/// ¿La vida pasó el umbral `thr·vida0` entre `prev` (antes del decaimiento)
/// y `now` (después)?
fn crossed(thr: f32, vida0: f32, prev: f32, now: f32) -> bool {
    now < vida0 * thr && prev >= vida0 * thr
}

/// ¿Hay AGUA en alguna de las 6 vecindades? (wiki Fire: el agua apaga).
fn water_adjacent(world: &World, (x, y, z): (i32, i32, i32)) -> bool {
    DIRS.iter()
        .any(|&(dx, dy, dz)| blocks::is_water(world.get(x + dx, y + dy, z + dz)))
}

/// ¿Arena o grava ENCIMA? (wiki Fire: "Placing Water, sand, and gravel
/// will also extinguish fire"; la grava que cae sobre el fuego también).
fn smothered_above(world: &World, (x, y, z): (i32, i32, i32)) -> bool {
    matches!(world.get(x, y + 1, z), blocks::SAND | blocks::GRAVEL)
}

/// Primer bloque INFLAMABLE en las 6 vecindades (orden fijo).
fn flammable_neighbor(world: &World, pos: (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    let (x, y, z) = pos;
    DIRS.iter().find_map(|&(dx, dy, dz)| {
        let n = (x + dx, y + dy, z + dz);
        blocks::flammable(world.get(n.0, n.1, n.2)).then_some(n)
    })
}

/// ¿Hay un bloque inflamable en las 6 vecindades de la celda?
fn adjacent_flammable(world: &World, pos: (i32, i32, i32)) -> bool {
    flammable_neighbor(world, pos).is_some()
}

/// Celda de PROPAGACIÓN determinista (wiki Fire): aire dentro del
/// envelope (1 hacia abajo, 1 lateral incluyendo diagonales, 4 hacia
/// arriba) y adyacente a un bloque inflamable. La elección entre
/// candidatos usa hash(posición, tick). `None` si no hay candidatos.
fn spread_target(world: &World, pos: (i32, i32, i32), tick: u64) -> Option<(i32, i32, i32)> {
    let (x, y, z) = pos;
    let mut candidates: Vec<(i32, i32, i32)> = Vec::new();
    for dy in -1..=4 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let t = (x + dx, y + dy, z + dz);
                if world.get(t.0, t.1, t.2) != blocks::AIR {
                    continue;
                }
                if adjacent_flammable(world, t) {
                    candidates.push(t);
                }
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    let mut h = 0x9E3779B97F4A7C15u64;
    h = mix(h, tick);
    h = mix(h, (x as u64) << 16 ^ (z as u64));
    Some(candidates[(h % candidates.len() as u64) as usize])
}

/// ¿La caja axis-aligned [min, max] toca alguna celda de FUEGO?
pub fn touches_fire_aabb(world: &World, min: Vec3, max: Vec3) -> bool {
    let x0 = (min.x - 1e-4).floor() as i32;
    let x1 = (max.x + 1e-4).floor() as i32;
    let y0 = (min.y - 1e-4).floor() as i32;
    let y1 = (max.y + 1e-4).floor() as i32;
    let z0 = (min.z - 1e-4).floor() as i32;
    let z1 = (max.z + 1e-4).floor() as i32;
    for y in y0..=y1 {
        for z in z0..=z1 {
            for x in x0..=x1 {
                if blocks::is_fire(world.get(x, y, z)) {
                    return true;
                }
            }
        }
    }
    false
}

/// Un tick de fuego (dt segundos). `tick` es un contador determinista
/// global (lo usa la elección de la celda de propagación).
///
/// Orden por celda: extinción (agua/arena-grava) → vida → consumo de
/// combustible → propagación. Después, el contacto con el fuego RENUEVA
/// la llama de jugador y mobs (el daño 1 HP/s lo aplica el sistema de
/// `burning` existente).
pub fn tick(
    world: &mut World,
    player: &mut Player,
    mobs: &mut MobManager,
    tick: u64,
    dt: f32,
    fx: &crate::weather::Fx,
) {
    // Snapshot: world.set modifica `fires` (registro/eliminación) durante
    // la iteración.
    let positions: Vec<(i32, i32, i32)> = world.fires.keys().copied().collect();
    for pos in positions {
        if !blocks::is_fire(world.get(pos.0, pos.1, pos.2)) {
            continue;
        }
        let Some(life) = world.fires.get(&pos).copied() else {
            continue;
        };
        let vida0 = initial_life(pos.0, pos.1, pos.2);
        // (1) Extinción por agua adyacente o arena/grava encima.
        if water_adjacent(world, pos) || smothered_above(world, pos) {
            world.set(pos.0, pos.1, pos.2, blocks::AIR);
            continue;
        }
        // Fase 16F (wiki Rain_2011 rev 205070: "It does not solidify
        // lava or put out torches, but it does put out fires"): la
        // lluvia apaga el fuego EXPUUESTO al cielo — la celda de
        // encima tiene luz de cielo ≥ 14 (mismo criterio de
        // exposición que el sol para los mobs). Las antorchas no
        // están en `fires` (la lluvia no las afecta) y la lava no se
        // solidifica (ROADMAP 16F §3.4).
        if fx.precip && world.sky_light_at(pos.0, pos.1 + 1, pos.2) >= 14 {
            world.set(pos.0, pos.1, pos.2, blocks::AIR);
            continue;
        }
        // (2) La vida decae; sin combustible el fuego se apaga solo.
        // Excepción 13D (wiki Fire: "[Netherrack] will burn forever
        // when lit on fire" + "The only block that burns forever is
        // netherrack"): el fuego sobre NETHERRACK es ETERNO — su vida
        // no decae (ni consume combustible: la netherrack no es
        // inflamable).
        let now = if world.get(pos.0, pos.1 - 1, pos.2) == blocks::NETHERRACK {
            life
        } else {
            life - dt
        };
        if now <= 0.0 {
            world.set(pos.0, pos.1, pos.2, blocks::AIR);
            continue;
        }
        world.fires.insert(pos, now);
        // (3) Consumo de combustible al cruzar umbrales de vida.
        for &thr in FUEL_THRESHOLDS.iter() {
            if crossed(thr, vida0, life, now) {
                if let Some(f) = flammable_neighbor(world, pos) {
                    world.set(f.0, f.1, f.2, blocks::FIRE);
                }
            }
        }
        // (4) Propagación al cruzar umbrales de vida.
        for &thr in SPREAD_THRESHOLDS.iter() {
            if crossed(thr, vida0, life, now) {
                if let Some(t) = spread_target(world, pos, tick) {
                    world.set(t.0, t.1, t.2, blocks::FIRE);
                }
            }
        }
    }

    // (5) Contacto: jugador y mobs se PRENDEN (wiki Fire: "any mobs and
    // players will be lit on fire if exposed to it"). El daño lo aplica
    // el sistema de burning existente (1 HP/s = 1/2 corazón/s).
    let p = player.pos;
    let hw = crate::player::HALF_WIDTH;
    if !player.dead
        && touches_fire_aabb(
            world,
            vec3(p.x - hw, p.y, p.z - hw),
            vec3(p.x + hw, p.y + crate::player::HEIGHT, p.z + hw),
        )
    {
        player.burning = crate::player::BURN_SECONDS;
    }
    for m in mobs.mobs.iter_mut() {
        // Fase 13D: los mobs del Nether son INMUNES al fuego (wiki
        // Ghast: "immune to fire and lava"; wiki Zombified Piglin:
        // "mostly immune to lava and fire"; el Blaze habita el fuego;
        // el Magma Cube vive en la lava). El fuego no los prende.
        if m.kind.is_nether_mob() {
            continue;
        }
        // Fase 13D: stats con tamaño (Magma Cubes).
        let st = crate::mobs::mob_stats(m.kind, m.size);
        let scale = if m.baby { 0.5 } else { 1.0 };
        let hwd = st.width * scale * 0.5;
        let hh = st.height * scale;
        if touches_fire_aabb(
            world,
            vec3(m.pos.x - hwd, m.pos.y, m.pos.z - hwd),
            vec3(m.pos.x + hwd, m.pos.y + hh, m.pos.z + hwd),
        ) {
            // Ignición nueva + renovación de la vida de la llama (10 s,
            // como el jugador). El daño 1 HP/s y el decaimiento viven en
            // el tick de mobs (`burn_timer`/`burn_life`).
            if !m.burning {
                m.burning = true;
                m.burn_timer = 20;
            }
            m.burn_life = 200;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WORLD_SEED;

    /// Escena de pruebas: caja de aire 8×8 sobre suelo de piedra en
    /// (46..54, 30, 46..54); devuelve el mundo con la caja limpia.
    fn scene() -> World {
        let mut w = World::new(WORLD_SEED);
        for y in 31..38 {
            for z in 46..54 {
                for x in 46..54 {
                    w.set(x, y, z, blocks::AIR);
                }
            }
        }
        for z in 46..54 {
            for x in 46..54 {
                w.set(x, 30, z, blocks::STONE);
            }
        }
        w.fires.clear();
        w
    }

    fn player_at(x: f32, y: f32, z: f32) -> Player {
        let mut p = Player::new(vec3(x, y, z));
        p.respawn(vec3(x, y, z));
        p
    }

    #[test]
    fn initial_life_is_deterministic_and_in_range() {
        for &(x, y, z) in &[
            (0, 0, 0),
            (50, 31, 50),
            (-7, 63, 128),
            (192, 0, 192),
        ] {
            let l = initial_life(x, y, z);
            assert!(
                (LIFE_MIN..LIFE_MAX).contains(&l),
                "vida {} fuera de rango en ({}, {}, {})",
                l,
                x,
                y,
                z
            );
            assert_eq!(l, initial_life(x, y, z), "vida no determinista");
        }
        // Variedad: no todas las posiciones comparten la misma vida.
        let mut distinct: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
        for i in 0..40 {
            distinct.insert((initial_life(46 + i, 31, 50) * 1000.0) as i64);
        }
        assert!(distinct.len() > 20, "vidas demasiado repetidas");
    }

    #[test]
    fn set_syncs_fire_registry() {
        let mut w = scene();
        // Colocar fuego registra con la vida determinista.
        w.set(50, 31, 50, blocks::FIRE);
        assert_eq!(w.fires.len(), 1);
        assert_eq!(
            w.fires.get(&(50, 31, 50)).copied().unwrap(),
            initial_life(50, 31, 50)
        );
        // FIRE -> FIRE conserva la vida restante (no la reinicia).
        w.fires.insert((50, 31, 50), 0.4);
        w.set(50, 31, 50, blocks::FIRE);
        assert_eq!(w.fires.get(&(50, 31, 50)).copied().unwrap(), 0.4);
        // Retirar el fuego borra la entrada.
        w.set(50, 31, 50, blocks::AIR);
        assert!(w.fires.is_empty());
    }

    #[test]
    fn fire_dies_out_without_fuel() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        w.set(50, 31, 50, blocks::FIRE);
        let vida0 = initial_life(50, 31, 50);
        // Sin inflamables ni agua alrededor: se apaga sola en <= vida0.
        let mut t = 0u64;
        let mut elapsed = 0.0;
        while blocks::is_fire(w.get(50, 31, 50)) && elapsed < vida0 + 0.5 {
            tick(&mut w, &mut p, &mut mobs, t, TICK_DT, &crate::weather::Fx::default());
            t += 1;
            elapsed += TICK_DT;
        }
        assert!(!blocks::is_fire(w.get(50, 31, 50)), "el fuego debería apagarse");
        assert!(w.fires.is_empty(), "el registro debería quedar vacío");
        assert!(elapsed <= vida0 + TICK_DT, "tardó demasiado: {} s", elapsed);
    }

    #[test]
    fn fire_on_netherrack_burns_forever() {
        // Wiki Fire: "[Netherrack] will burn forever when lit on
        // fire" + "The only block that burns forever is netherrack".
        // Fase 13D: el tick de fuego NO decae la vida sobre
        // netherrack (fuego eterno del Nether).
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(9);
        w.set(50, 30, 50, blocks::NETHERRACK);
        w.set(50, 31, 50, blocks::FIRE);
        // 5 minutos de juego: la llama persiste sobre netherrack.
        for i in 0..6000 {
            tick(&mut w, &mut p, &mut mobs, i, TICK_DT, &crate::weather::Fx::default());
        }
        assert!(
            blocks::is_fire(w.get(50, 31, 50)),
            "la netherrack arde para siempre"
        );
        assert!(w.fires.contains_key(&(50, 31, 50)), "registro intacto");
        // Control: sobre PIEDRA el fuego se apaga (lo de siempre).
        w.set(52, 31, 52, blocks::FIRE);
        let vida0 = initial_life(52, 31, 52);
        let mut t = 6000u64;
        let mut elapsed = 0.0;
        while blocks::is_fire(w.get(52, 31, 52)) && elapsed < vida0 + 0.5 {
            tick(&mut w, &mut p, &mut mobs, t, TICK_DT, &crate::weather::Fx::default());
            t += 1;
            elapsed += TICK_DT;
        }
        assert!(
            !blocks::is_fire(w.get(52, 31, 52)),
            "la piedra NO arde para siempre"
        );
    }

    #[test]
    fn water_extinguishes_fire() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        w.set(50, 31, 50, blocks::FIRE);
        w.set(51, 31, 50, blocks::WATER_BASE);
        tick(&mut w, &mut p, &mut mobs, 0, TICK_DT, &crate::weather::Fx::default());
        assert!(!blocks::is_fire(w.get(50, 31, 50)), "el agua debería apagarlo");
        assert!(w.fires.is_empty());
    }

    #[test]
    fn sand_or_gravel_above_extinguishes_fire() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        w.set(50, 31, 50, blocks::FIRE);
        w.set(50, 32, 50, blocks::SAND);
        tick(&mut w, &mut p, &mut mobs, 0, TICK_DT, &crate::weather::Fx::default());
        assert!(!blocks::is_fire(w.get(50, 31, 50)), "la arena debería ahogarlo");

        w.set(52, 31, 50, blocks::FIRE);
        w.set(52, 32, 50, blocks::GRAVEL);
        tick(&mut w, &mut p, &mut mobs, 1, TICK_DT, &crate::weather::Fx::default());
        assert!(!blocks::is_fire(w.get(52, 31, 50)), "la grava debería ahogarlo");
    }

    #[test]
    fn fire_consumes_adjacent_flammable() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        // Fuego junto a tablones: el primer umbral de combustible (0.75 de
        // la vida inicial >= 0.75 s) se cruza en <= 3 ticks.
        w.set(50, 31, 50, blocks::FIRE);
        w.set(51, 31, 50, blocks::OAK_PLANKS);
        for t in 0..5u64 {
            tick(&mut w, &mut p, &mut mobs, t, TICK_DT, &crate::weather::Fx::default());
            if blocks::is_fire(w.get(51, 31, 50)) {
                return; // consumido ✓
            }
        }
        panic!("los tablones deberían arder (quedan: {})", {
            let id = w.get(51, 31, 50);
            blocks::name(id)
        });
    }

    #[test]
    fn fire_spreads_near_flammables() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        // Muro de tablones junto al fuego: hay candidatos de propagación
        // (aire adyacente a inflamable dentro del envelope).
        w.set(50, 31, 50, blocks::FIRE);
        w.set(51, 31, 50, blocks::OAK_PLANKS);
        w.set(51, 32, 50, blocks::OAK_PLANKS);
        let mut grew = false;
        for t in 0..12u64 {
            tick(&mut w, &mut p, &mut mobs, t, TICK_DT, &crate::weather::Fx::default());
            if w.fires.len() >= 2 {
                grew = true;
                break;
            }
        }
        assert!(grew, "el fuego debería propagarse/consumir ({} fuegos)", w.fires.len());
    }

    #[test]
    fn fire_does_not_spread_without_flammables() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        // Solo piedra alrededor: "If nothing flammable is adjacent to it,
        // the flames will not spread, and will die out". El fuego NO se
        // propaga (a lo sumo queda la celda original) y termina
        // apagándose solo (vida finita <= 3 s = <= 12 ticks).
        w.set(50, 31, 50, blocks::FIRE);
        for t in 0..16u64 {
            tick(&mut w, &mut p, &mut mobs, t, TICK_DT, &crate::weather::Fx::default());
            assert!(w.fires.len() <= 1, "no debería propagarse sin inflamables");
        }
        assert!(!blocks::is_fire(w.get(50, 31, 50)));
    }

    #[test]
    fn player_touching_fire_catches_it() {
        let mut w = scene();
        let mut p = player_at(50.5, 31.0, 50.5); // dentro de la celda de fuego
        let mut mobs = MobManager::new(7);
        w.set(50, 31, 50, blocks::FIRE);
        assert_eq!(p.burning, 0.0);
        tick(&mut w, &mut p, &mut mobs, 0, TICK_DT, &crate::weather::Fx::default());
        assert_eq!(p.burning, crate::player::BURN_SECONDS);
        // Fuera del fuego no se renueva (se apaga con el tiempo).
        let mut p2 = player_at(52.5, 31.0, 50.5);
        tick(&mut w, &mut p2, &mut mobs, 1, TICK_DT, &crate::weather::Fx::default());
        assert_eq!(p2.burning, 0.0);
    }

    #[test]
    fn mob_touching_fire_catches_it() {
        let mut w = scene();
        let mut p = player_at(10.5, 20.0, 10.5);
        let mut mobs = MobManager::new(7);
        w.set(50, 31, 50, blocks::FIRE);
        let id = mobs.spawn_at(crate::mobs::MobKind::Pig, vec3(50.5, 31.0, 50.5));
        tick(&mut w, &mut p, &mut mobs, 0, TICK_DT, &crate::weather::Fx::default());
        let m = mobs.mobs.iter().find(|m| m.id == id).unwrap();
        assert!(m.burning, "el mob debería arder");
        assert!(m.burn_timer > 0);
    }

    #[test]
    fn touches_fire_aabb_boundaries() {
        let mut w = scene();
        w.set(50, 31, 50, blocks::FIRE);
        // Caja que toca la celda de fuego por debajo/side.
        assert!(touches_fire_aabb(
            &w,
            vec3(49.8, 30.9, 49.8),
            vec3(50.2, 31.2, 50.2)
        ));
        // Caja lejana: no toca.
        assert!(!touches_fire_aabb(
            &w,
            vec3(52.0, 31.0, 52.0),
            vec3(52.6, 32.8, 52.6)
        ));
    }

    #[test]
    fn fire_is_not_solid_and_emits_light() {
        assert!(!blocks::is_solid(blocks::FIRE));
        assert!(!blocks::is_opaque(blocks::FIRE));
        assert_eq!(blocks::light_emission(blocks::FIRE), 15);
        assert!(blocks::breakable(blocks::FIRE));
        assert_eq!(blocks::def(blocks::FIRE).hardness, 0.0);
        assert!(!blocks::def(blocks::FIRE).placeable);
    }
}
