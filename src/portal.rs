//! Fase 13B — Portal de obsidiana (wiki Nether Portal, rev 2011-11-15).
//!
//! Reglas congeladas de la wiki:
//! - "It consists of a frame of Obsidian, four blocks wide, by five
//!   blocks tall. The corners of the frame are not required, and only
//!   serve for aesthetic purposes." → marco FIJO 4×5 (interior 2×3),
//!   esquinas opcionales.
//! - "Once the frame is constructed, the player then sets the space
//!   inside the frame on fire, using a Flint and Steel ... This creates
//!   6 portal blocks inside the frame, resembling a vortex." → el clic
//!   derecho con FAS sobre obsidiana del marco rellena las 6 celdas
//!   interiores con NETHER_PORTAL.
//! - "Like Bedrock, portal blocks cannot be broken (although they can
//!   disappear)" + "As of the 1.9 prerelease, it is possible to smash
//!   portals by simply punching them." → el portal NO se mina
//!   (`breakable` lo excluye); un GOLPE lo apaga entero (la agrupación
//!   conectada de celdas de portal).
//! - "They will also be deactivated if water or lava flows through the
//!   frame." + Trivia: "pour a bucket of water or lava next to the
//!   portal, so that the liquid flows into it" → un fluido que intenta
//!   entrar en una celda de portal apaga el portal y ocupa la celda.
//!   El hook de `World::set` cubre las sobrescrituras directas.
//! - "It is possible to 're-ignite' portals by setting the space inside
//!   the frame on fire once again." → encender de nuevo es try_ignite
//!   sobre obsidiana del marco (el interior vuelve a estar AIR).
//! - "Contrary to popular belief, a fire lit next to a portal cannot
//!   deactivate it." → el fuego NO toca el portal (no es inflamable y
//!   la propagación solo escribe en AIR).
//! - Wiki Obsidian: "break one of the blocks in the gate ... This
//!   destroys the gate" → romper obsidiana del marco apaga el portal.
//!
//! El marco es un PLANO vertical: eje 0 = plano XY (fijo z, ancho en x)
//! o eje 1 = plano ZY (fijo x, ancho en z). El escaneo ancla la caja
//! 4×5 en la celda clicada (puede ser cualquier celda de la caja:
//! requerida, esquina o … el interior nunca puede ser obsidiana en un
//! marco válido con portal, así que no hay ambigüedad real).
//!
//! Simplificaciones documentadas: 13B NO teletransporta (eso es 13C);
//! la ignición alternativa "lava + bloque inflamable" (wiki L3) y los
//! disparadores de explosión (TNT/cama/creeper/fireball de ghast) no
//! existen en este juego todavía.

use crate::blocks;
use crate::world::World;

/// Anchura del marco (4 bloques) y altura (5 bloques); el interior es
/// 2×3 = 6 celdas (wiki Nether Portal).
pub const FRAME_W: i32 = 4;
pub const FRAME_H: i32 = 5;
pub const INNER_W: i32 = FRAME_W - 2;
pub const INNER_H: i32 = FRAME_H - 2;

/// Direcciones de las 6 vecindades (BFS del clúster de portal).
const DIRS6: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Caja de marco: (eje, anchor_x, anchor_y, anchor_z). Eje 0 = plano XY
/// (el ancho recorre x desde anchor_x; z fijo = anchor_z). Eje 1 = plano
/// ZY (el ancho recorre z desde anchor_z; x fijo = anchor_x). El anchor
/// es la esquina INFERIOR-IZQUIERDA del 4×5.
pub type FrameBox = (u8, i32, i32, i32);

/// Celda (anchor + du en el ancho, dy en altura) de una caja.
#[inline]
pub(crate) fn fb_cell(fb: FrameBox, du: i32, dy: i32) -> (i32, i32, i32) {
    match fb.0 {
        0 => (fb.1 + du, fb.2 + dy, fb.3),
        _ => (fb.1, fb.2 + dy, fb.3 + du),
    }
}

/// Las 10 celdas REQUERIDAS del marco en coordenadas locales (du, dy):
/// filas inferior/superior SIN esquinas (2+2) + columnas laterales
/// completas (3+3). Las 4 esquinas NO están incluidas — wiki Obsidian:
/// "at least 10 blocks (14 for a full frame)" y wiki Nether Portal:
/// "The corners of the frame are not required, and only serve for
/// aesthetic purposes". El llamador las convierte con [`fb_cell`].
fn required_cells() -> Vec<(i32, i32)> {
    let mut out = Vec::with_capacity(10);
    // Filas inferior (dy=0) y superior (dy=FRAME_H-1) SIN esquinas.
    for du in 1..FRAME_W - 1 {
        out.push((du, 0));
        out.push((du, FRAME_H - 1));
    }
    // Columnas laterales completas (du=0 y du=FRAME_W-1), dy=1..4.
    for dy in 1..FRAME_H - 1 {
        out.push((0, dy));
        out.push((FRAME_W - 1, dy));
    }
    out
}

/// Las 6 celdas interiores (2×3) que se rellenan con NETHER_PORTAL.
fn inner_cells(fb: FrameBox) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::with_capacity(6);
    for dy in 1..INNER_H + 1 {
        for du in 1..INNER_W + 1 {
            out.push(fb_cell(fb, du, dy));
        }
    }
    out
}

/// ¿El anillo de 10 celdas requeridas es obsidiana? (las esquinas son
/// opcionales y NO se miran; el interior tampoco).
fn frame_ring_complete(world: &World, fb: FrameBox) -> bool {
    required_cells()
        .iter()
        .all(|&(du, dy)| {
            let (x, y, z) = fb_cell(fb, du, dy);
            world.get(x, y, z) == blocks::OBSIDIAN
        })
}

/// ¿Marco válido para ENCENDER? Anillo completo + interior 2×3 todo AIR
/// (wiki: "sets the space inside the frame on fire" — el interior debe
/// estar vacío; un interior obstruido no enciende).
fn frame_valid(world: &World, fb: FrameBox) -> bool {
    if !frame_ring_complete(world, fb) {
        return false;
    }
    inner_cells(fb)
        .iter()
        .all(|&(x, y, z)| world.get(x, y, z) == blocks::AIR)
}

/// Las 40 cajas 4×5 candidatas que contienen la celda (x,y,z): 20 por
/// cada orientación (el anchor recorre las 20 posiciones posibles para
/// que la celda clicada caiga dentro de la caja). Orden determinista:
/// eje 0 (plano XY) primero, luego eje 1 (plano ZY).
pub fn candidate_boxes(x: i32, y: i32, z: i32) -> Vec<FrameBox> {
    let mut out = Vec::with_capacity(40);
    let y0 = y - (FRAME_H - 1);
    let x0 = x - (FRAME_W - 1);
    let z0 = z - (FRAME_W - 1);
    for ay in y0..=y {
        for ax in x0..=x {
            out.push((0, ax, ay, z));
        }
    }
    for ay in y0..=y {
        for az in z0..=z {
            out.push((1, x, ay, az));
        }
    }
    out
}

/// Intenta encender un portal (wiki Nether Portal: el clic derecho con
/// Flint and Steel sobre el marco "sets the space inside the frame on
/// fire ... creates 6 portal blocks"). `try_ignite` exige que la celda
/// sea OBSIDIANA y pertenezca (dentro de su caja 4×5) a un marco
/// válido. Si enciende, rellena el interior con NETHER_PORTAL y
/// devuelve true; el desgaste del FAS lo aplica el llamador
/// (`use_flint_and_steel`: TODO clic derecho gasta 1 uso, wiki FAS).
pub fn try_ignite(world: &mut World, x: i32, y: i32, z: i32) -> bool {
    if world.get(x, y, z) != blocks::OBSIDIAN {
        return false;
    }
    for fb in candidate_boxes(x, y, z) {
        if frame_valid(world, fb) {
            for &(ix, iy, iz) in &inner_cells(fb) {
                world.set(ix, iy, iz, blocks::NETHER_PORTAL);
            }
            return true;
        }
    }
    false
}

/// BFS: clúster CONEXO de celdas de portal que contiene `start` (que
/// debe ser NETHER_PORTAL; si no, devuelve vacío). En el juego normal
/// el clúster son las 6 celdas interiores de un marco; el BFS lo
/// encuentra sin necesidad de registro (los portales PERSISTEN en los
/// chunks — a diferencia del fuego — y son voxels regulares).
fn collect_cluster(world: &World, start: (i32, i32, i32)) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    if world.get(start.0, start.1, start.2) != blocks::NETHER_PORTAL {
        return out;
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut queue = vec![start];
    seen.insert(start);
    while let Some(p) = queue.pop() {
        out.push(p);
        for &(dx, dy, dz) in &DIRS6 {
            let q = (p.0 + dx, p.1 + dy, p.2 + dz);
            if seen.insert(q) && world.get(q.0, q.1, q.2) == blocks::NETHER_PORTAL {
                queue.push(q);
            }
        }
    }
    out
}

/// Apaga el portal: elimina la agrupación conectada que contiene
/// (x,y,z). Devuelve cuántas celdas eliminó (0 si no hay portal ahí).
/// Golpe del jugador (wiki: "smash portals by simply punching them") y
/// uso interno de las demás desactivaciones. La guarda `portal_sweep`
/// evita que el hook de `World::set` recursorice.
pub fn deactivate_at(world: &mut World, x: i32, y: i32, z: i32) -> usize {
    let cells = collect_cluster(world, (x, y, z));
    if cells.is_empty() {
        return 0;
    }
    let prev = world.portal_sweep;
    world.portal_sweep = true;
    for &(cx, cy, cz) in &cells {
        world.set(cx, cy, cz, blocks::AIR);
    }
    world.portal_sweep = prev;
    cells.len()
}

/// Barrido tras SOBRESCRIBIR una celda de portal con otro bloque (el
/// hook de `World::set`): la celda ya no es portal; se elimina el resto
/// del clúster conectado por sus 6 vecindades. Wiki Nether Portal: los
/// fluidos que entran desactivan el portal ("deactivated if water or
/// lava flows through the frame") y los bloques foráneos adyacentes
/// hacen que el portal "remove itself".
pub fn sweep_around(world: &mut World, x: i32, y: i32, z: i32) {
    let prev = world.portal_sweep;
    world.portal_sweep = true;
    for &(dx, dy, dz) in &DIRS6 {
        let q = (x + dx, y + dy, z + dz);
        let cells = collect_cluster(world, q);
        for &(cx, cy, cz) in &cells {
            world.set(cx, cy, cz, blocks::AIR);
        }
    }
    world.portal_sweep = prev;
}

/// Desactiva el portal asociado a la obsidiana en (x,y,z) ANTES de
/// romperla (wiki Obsidian: "break one of the blocks in the gate ...
/// This destroys the gate"). Busca las cajas 4×5 ancladas en la celda:
/// si un anillo está completo y su interior tiene celdas de portal, esa
/// obsidiana formaba parta del marco → el portal entero muere. Se llama
/// desde `do_break` ANTES de poner AIR la obsidiana (el anillo sigue
/// completo en ese momento).
pub fn deactivate_frames_around(world: &mut World, x: i32, y: i32, z: i32) -> bool {
    for fb in candidate_boxes(x, y, z) {
        if !frame_ring_complete(world, fb) {
            continue;
        }
        for &(ix, iy, iz) in &inner_cells(fb) {
            if world.get(ix, iy, iz) == blocks::NETHER_PORTAL {
                return deactivate_at(world, ix, iy, iz) > 0;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::WORLD_SEED;
    use macroquad::prelude::vec3;

    /// Escena de pruebas: caja de aire grande (44..60, 44..58, 44..60)
    /// con suelo de piedra en y=43. Marco de ejemplo en el plano XY
    /// z=50, anchor (48, 44): anillo completo = 14 obsidiana.
    fn scene() -> World {
        let mut w = World::new(WORLD_SEED);
        for y in 44..58 {
            for z in 44..60 {
                for x in 44..60 {
                    w.set(x, y, z, blocks::AIR);
                }
            }
        }
        for z in 44..60 {
            for x in 44..60 {
                w.set(x, 43, z, blocks::STONE);
            }
        }
        w
    }

    /// Marco COMPLETO (14 obsidiana, con esquinas) en el plano XY z=50
    /// con anchor (48, 44): solo el ANILLO (fila inferior + fila
    /// superior + columnas laterales), el interior 2×3 queda AIR.
    /// Devuelve las 6 celdas interiores.
    fn build_full_frame(w: &mut World) -> Vec<(i32, i32, i32)> {
        let fb = (0, 48, 44, 50);
        // Filas inferior (dy=0) y superior (dy=FRAME_H-1), con esquinas.
        for du in 0..FRAME_W {
            for dy in [0, FRAME_H - 1] {
                let (x, y, z) = fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        // Columnas laterales (du=0 y du=FRAME_W-1), sin esquinas.
        for dy in 1..FRAME_H - 1 {
            for du in [0, FRAME_W - 1] {
                let (x, y, z) = fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        inner_cells(fb)
    }

    #[test]
    fn full_frame_ignites_six_portal_blocks() {
        let mut w = scene();
        let inner = build_full_frame(&mut w);
        // Clic sobre una celda del anillo (columna izquierda, dy=1).
        let side = fb_cell((0, 48, 44, 50), 0, 1);
        assert!(try_ignite(&mut w, side.0, side.1, side.2));
        for &(x, y, z) in &inner {
            assert_eq!(
                w.get(x, y, z),
                blocks::NETHER_PORTAL,
                "interior ({}, {}, {}) sin portal",
                x,
                y,
                z
            );
        }
        assert_eq!(inner.len(), 6);
    }

    #[test]
    fn economy_frame_without_corners_ignites() {
        let mut w = scene();
        // Marco ECONÓMICO (wiki: esquinas "not required"): solo las 10
        // celdas requeridas (filas inferior/superior sin esquinas +
        // columnas laterales); las 4 esquinas quedan AIR.
        let fb = (0, 48, 44, 50);
        for du in 1..FRAME_W - 1 {
            for dy in [0, FRAME_H - 1] {
                let (x, y, z) = fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        for dy in 1..FRAME_H - 1 {
            for du in [0, FRAME_W - 1] {
                let (x, y, z) = fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        // Esquinas garantizadas AIR.
        for &(dx, dy) in &[(0, 0), (FRAME_W - 1, 0), (0, FRAME_H - 1), (FRAME_W - 1, FRAME_H - 1)]
        {
            let (x, y, z) = fb_cell(fb, dx, dy);
            assert_eq!(w.get(x, y, z), blocks::AIR);
        }
        let top = fb_cell(fb, 1, FRAME_H - 1);
        assert!(try_ignite(&mut w, top.0, top.1, top.2));
        for &(x, y, z) in &inner_cells(fb) {
            assert_eq!(w.get(x, y, z), blocks::NETHER_PORTAL);
        }
    }

    #[test]
    fn zy_axis_frame_ignites() {
        let mut w = scene();
        // Marco en el plano ZY (x fijo = 50, ancho en z desde 46).
        let fb = (1, 50, 44, 46);
        // Solo el anillo (14 obsidiana con esquinas); interior AIR.
        for du in 0..FRAME_W {
            for dy in [0, FRAME_H - 1] {
                let (x, y, z) = fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        for dy in 1..FRAME_H - 1 {
            for du in [0, FRAME_W - 1] {
                let (x, y, z) = fb_cell(fb, du, dy);
                w.set(x, y, z, blocks::OBSIDIAN);
            }
        }
        let side = fb_cell(fb, FRAME_W - 1, 2);
        assert!(try_ignite(&mut w, side.0, side.1, side.2));
        for &(x, y, z) in &inner_cells(fb) {
            assert_eq!(w.get(x, y, z), blocks::NETHER_PORTAL);
        }
    }

    #[test]
    fn incomplete_frame_does_not_ignite() {
        let mut w = scene();
        let inner = build_full_frame(&mut w);
        // Falta una celda requerida (columna derecha, dy=2).
        let missing = fb_cell((0, 48, 44, 50), FRAME_W - 1, 2);
        w.set(missing.0, missing.1, missing.2, blocks::AIR);
        let side = fb_cell((0, 48, 44, 50), 0, 1);
        assert!(!try_ignite(&mut w, side.0, side.1, side.2));
        for &(x, y, z) in &inner {
            assert_eq!(w.get(x, y, z), blocks::AIR);
        }
    }

    #[test]
    fn blocked_interior_does_not_ignite() {
        let mut w = scene();
        build_full_frame(&mut w);
        // Interior obstruido: una tabla en el interior.
        let (bx, by, bz) = inner_cells((0, 48, 44, 50))[0];
        w.set(bx, by, bz, blocks::OAK_PLANKS);
        let side = fb_cell((0, 48, 44, 50), 0, 1);
        assert!(!try_ignite(&mut w, side.0, side.1, side.2));
        // Sin portal en el resto del interior.
        assert_eq!(w.get(bx, by, bz), blocks::OAK_PLANKS);
        for &(x, y, z) in &inner_cells((0, 48, 44, 50))[1..] {
            assert_eq!(w.get(x, y, z), blocks::AIR);
        }
    }

    #[test]
    fn lone_obsidian_does_not_ignite() {
        let mut w = scene();
        // Obsidiana suelta (lejos de cualquier marco): no enciende.
        w.set(46, 44, 46, blocks::OBSIDIAN);
        assert!(!try_ignite(&mut w, 46, 44, 46));
        // Ni sobre una celda que no es obsidiana.
        w.set(47, 44, 46, blocks::STONE);
        assert!(!try_ignite(&mut w, 47, 44, 46));
    }

    #[test]
    fn deactivate_at_removes_whole_cluster() {
        let mut w = scene();
        let inner = build_full_frame(&mut w);
        assert!(try_ignite(&mut w, 48, 45, 50));
        let (px, py, pz) = inner[0];
        assert_eq!(deactivate_at(&mut w, px, py, pz), 6);
        for &(x, y, z) in &inner {
            assert_eq!(w.get(x, y, z), blocks::AIR);
        }
        // El anillo de obsidiana SOBREVEVE (solo mueren las celdas de
        // portal — wiki: golpear el portal lo desactiva, no lo rompe).
        let side = fb_cell((0, 48, 44, 50), 0, 1);
        assert_eq!(w.get(side.0, side.1, side.2), blocks::OBSIDIAN);
        // Re-ignición (wiki: "possible to re-ignite portals").
        assert!(try_ignite(&mut w, side.0, side.1, side.2));
    }

    #[test]
    fn deactivate_at_on_air_is_noop() {
        let mut w = scene();
        assert_eq!(deactivate_at(&mut w, 49, 45, 50), 0);
    }

    #[test]
    fn breaking_frame_obsidian_destroys_gate() {
        let mut w = scene();
        build_full_frame(&mut w);
        assert!(try_ignite(&mut w, 48, 45, 50));
        // Romper la obsidiana del anillo (simula do_break ANTES de
        // poner AIR): el portal entero muere (wiki Obsidian).
        let side = fb_cell((0, 48, 44, 50), 0, 2);
        assert!(deactivate_frames_around(&mut w, side.0, side.1, side.2));
        for &(x, y, z) in &inner_cells((0, 48, 44, 50)) {
            assert_eq!(w.get(x, y, z), blocks::AIR);
        }
        // Obsidiana intacta todavía (el llamador la rompe después).
        assert_eq!(w.get(side.0, side.1, side.2), blocks::OBSIDIAN);
    }

    #[test]
    fn breaking_unrelated_obsidian_leaves_portal() {
        let mut w = scene();
        build_full_frame(&mut w);
        assert!(try_ignite(&mut w, 48, 45, 50));
        // Obsidiana ajena al marco (fuera de las cajas candidatas del
        // anillo… dentro del área de la escena pero a >4 bloques del
        // marco): el portal sobrevive.
        w.set(58, 44, 58, blocks::OBSIDIAN);
        assert!(!deactivate_frames_around(&mut w, 58, 44, 58));
        for &(x, y, z) in &inner_cells((0, 48, 44, 50)) {
            assert_eq!(w.get(x, y, z), blocks::NETHER_PORTAL);
        }
    }

    #[test]
    fn water_overwrite_deactivates_cluster() {
        let mut w = scene();
        build_full_frame(&mut w);
        assert!(try_ignite(&mut w, 48, 45, 50));
        // El hook de World::set: sobrescribir una celda de portal con
        // agua apaga el clúster completo (wiki: los fluidos que entran
        // desactivan el portal). La celda del agua conserva el agua.
        let (wx, wy, wz) = inner_cells((0, 48, 44, 50))[0];
        w.set(wx, wy, wz, blocks::WATER_BASE);
        assert_eq!(w.get(wx, wy, wz), blocks::WATER_BASE);
        for &(x, y, z) in &inner_cells((0, 48, 44, 50))[1..] {
            assert_eq!(w.get(x, y, z), blocks::AIR);
        }
    }

    #[test]
    fn fire_next_to_portal_does_not_deactivate() {
        let mut w = scene();
        build_full_frame(&mut w);
        assert!(try_ignite(&mut w, 48, 45, 50));
        // Wiki: "a fire lit next to a portal cannot deactivate it".
        let (fx, fy, fz) = fb_cell((0, 48, 44, 50), 0, 1);
        // Fuego pegado al anillo (celda adyacente exterior al marco).
        w.set(fx - 1, fy, fz, blocks::FIRE);
        let mut player = crate::player::Player::new(vec3(50.0, 44.0, 50.0));
        player.respawn(vec3(50.0, 44.0, 50.0));
        let mut mobs = crate::mobs::MobManager::new(1337);
        for t in 0..16u64 {
            crate::fire::tick(&mut w, &mut player, &mut mobs, t, 0.25, &crate::weather::Fx::default());
        }
        for &(x, y, z) in &inner_cells((0, 48, 44, 50)) {
            assert_eq!(
                w.get(x, y, z),
                blocks::NETHER_PORTAL,
                "el portal murió con fuego al lado ({} ticks de fuego)",
                16
            );
        }
    }

    #[test]
    fn portal_block_properties_match_wiki() {
        let d = blocks::def(blocks::NETHER_PORTAL);
        assert_eq!(d.name, "Nether Portal");
        assert!(!d.solid, "el portal no colisiona (el jugador atraviesa)");
        assert!(d.opaque, "caras portal-portal culled (glass-like)");
        assert!(!d.placeable, "cannot be placed with modding");
        assert!(d.hardness < 0.0, "irrompible como Bedrock");
        assert!(!blocks::breakable(blocks::NETHER_PORTAL));
        assert_eq!(blocks::light_emission(blocks::NETHER_PORTAL), 11);
        assert_eq!(
            crate::items::drops_for(blocks::NETHER_PORTAL, 0.0, None).len(),
            0,
            "el portal no suelta ítems"
        );
    }
}
