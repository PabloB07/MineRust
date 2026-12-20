//! Motor de luz (Fase 8; wiki [Light](https://minecraft.wiki/w/Light)).
//!
//! Modelo de luz de Minecraft (fiel a Java 1.0 en lo esencial):
//!
//! - Niveles de luz enteros 0..=15.
//! - **Luz de cielo**: las celdas con vista directa al cielo reciben luz
//!   15; se propaga hacia abajo SIN atenuación a través de bloques no
//!   opacos y en horizontal/vertical con -1 por bloque. Los bloques
//!   opacos la bloquean por completo; el cristal y la antorcha (no
//!   opacos) la dejan pasar. Fase 11: el agua atenúa -3 por celda en
//!   cualquier dirección (wiki Water 2011) y el barrido de siembra para
//!   en ella, así el fondo del océano queda oscuro.
//! - **Luz de bloque**: las antorchas emiten nivel 14 (wiki Torch:
//!   "Luminous: Yes (14)") y se propaga con -1 por bloque a través de
//!   celdas no opacas.
//! - **Luz de cielo interna** (wiki Light): de noche la fuente de luz de
//!   cielo baja (tabla de [`crate::time`]); la luz internal de una celda
//!   es `I - (15 - sky_geométrica)`, de modo que bajo techo la noche es
//!   oscuridad total. La luz final para renderizado/spawn es
//!   `max(luz_internal, luz_bloque)`.
//!
//! Recálculo: al generar/cargar el mundo se hace un recálculo completo;
//! al editar un bloque solo se recalcula una región local de radio
//! [`REGION_RADIUS`]. Exactitud de la región: una edición en el centro
//! solo puede afectar celdas a distancia de taxicab <= 15 (luz de cielo
//! 15 / antorcha 14), y la cáscara de la región está a >= 17, de modo que
//! los valores de la cáscara son invariantes y el resultado local es
//! idéntico al del recálculo completo (hay un test que lo comprueba).

use crate::blocks::{self, AIR};
use crate::world::{
    CHUNK_AREA, CHUNK_SIZE, CHUNKS_X, WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z,
};

/// Radio de la región de recálculo local al editar un bloque.
pub const REGION_RADIUS: i32 = 16;
/// Radio extra para buscar emisores de luz que puedan iluminar la región
/// (antorcha 14 + margen): un emisor más lejos no alcanza.
const EMITTER_SCAN_RADIUS: i32 = REGION_RADIUS + 14;

/// Direcciones de las 6 caras vecinas.
const DIRS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Datos de luz del mundo: dos planos de bytes (luz de cielo geométrica y
/// luz de bloque), indexados como `x + z*WORLD_SIZE_X + y*WORLD_SIZE_X*WORLD_SIZE_Z`.
pub struct LightData {
    /// Luz de cielo geométrica (fuente 15, independiente de la hora).
    sky: Vec<u8>,
    /// Luz de bloque (BFS desde emisores).
    block: Vec<u8>,
}

/// Índice lineal de una celda en los planos de luz.
#[inline]
fn idx(x: usize, y: usize, z: usize) -> usize {
    x + z * WORLD_SIZE_X + y * WORLD_SIZE_X * WORLD_SIZE_Z
}

/// Consulta de bloque cruda sobre el vector de chunks (misma semántica que
/// `World::get`: fuera del mundo = AIR). Vive aquí para poder recalcular
/// luz sin prestar `&World` entero (el plan de luz se presta aparte).
#[inline]
fn block_at(chunks: &[[u8; CHUNK_AREA]], x: i32, y: i32, z: i32) -> u8 {
    if x < 0 || y < 0 || z < 0 {
        return AIR;
    }
    let (x, y, z) = (x as usize, y as usize, z as usize);
    if x >= WORLD_SIZE_X || y >= WORLD_HEIGHT || z >= WORLD_SIZE_Z {
        return AIR;
    }
    let ci = (z / CHUNK_SIZE) * CHUNKS_X + x / CHUNK_SIZE;
    chunks[ci][x % CHUNK_SIZE + CHUNK_SIZE * (z % CHUNK_SIZE) + CHUNK_SIZE * CHUNK_SIZE * y]
}

impl LightData {
    /// Datos de luz vacíos (todo a oscuras; se recalculan al generar/cargar).
    pub fn new() -> LightData {
        let n = WORLD_SIZE_X * WORLD_SIZE_Z * WORLD_HEIGHT;
        LightData {
            sky: vec![0; n],
            block: vec![0; n],
        }
    }

    /// Luz de cielo geométrica en una celda. Fuera del mundo: por encima y
    /// en horizontal se trata como cielo abierto (15) para que los bordes
    /// del mundo se iluminen de forma natural; por debajo, 0.
    #[inline]
    pub fn sky_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if y >= WORLD_HEIGHT as i32 {
            return 15;
        }
        if y < 0 {
            return 0;
        }
        if x < 0 || z < 0 || x >= WORLD_SIZE_X as i32 || z >= WORLD_SIZE_Z as i32 {
            return 15;
        }
        self.sky[idx(x as usize, y as usize, z as usize)]
    }

    /// Luz de bloque en una celda (fuera del mundo: 0).
    #[inline]
    pub fn block_at_light(&self, x: i32, y: i32, z: i32) -> u8 {
        if x < 0 || y < 0 || z < 0 || x >= WORLD_SIZE_X as i32 || y >= WORLD_HEIGHT as i32 || z >= WORLD_SIZE_Z as i32
        {
            return 0;
        }
        self.block[idx(x as usize, y as usize, z as usize)]
    }

    /// Luz FINAL (0..15) de una celda para una luz de cielo interna `I`:
    /// `max(I - (15 - sky_geométrica), luz_bloque)` (wiki Light).
    #[inline]
    pub fn final_light(&self, x: i32, y: i32, z: i32, internal_sky: u8) -> u8 {
        let sky = self.sky_at(x, y, z);
        let internal = internal_sky.saturating_sub(15 - sky);
        internal.max(self.block_at_light(x, y, z))
    }

    /// Recálculo COMPLETO (generación de mundo y carga de guardado).
    /// Primero la luz de cielo (barrido de columnas + BFS), después la
    /// luz de bloque (emisores + BFS).
    pub fn full_recompute(&mut self, chunks: &[[u8; CHUNK_AREA]]) {
        self.sky.iter_mut().for_each(|v| *v = 0);
        self.block.iter_mut().for_each(|v| *v = 0);

        // 1) Luz de cielo: cada celda con vista directa al cielo (desde el
        //    techo del mundo hacia abajo hasta el primer bloque opaco) es
        //    una fuente 15. Fase 11: el barrido TAMBIÉN para en el agua —
        //    las celdas de agua NO se siembran con 15; reciben su luz por
        //    propagación desde el aire de encima con atenuación -3 por
        //    celda (wiki Water 2011: la luz se reduce al entrar al agua),
        //    de modo que el fondo del océano queda oscuro.
        let mut queue: Vec<usize> = Vec::with_capacity(1 << 18);
        for z in 0..WORLD_SIZE_Z {
            for x in 0..WORLD_SIZE_X {
                let mut y = WORLD_HEIGHT as i32 - 1;
                while y >= 0 {
                    let b = block_at(chunks, x as i32, y, z as i32);
                    if blocks::is_opaque(b) || blocks::is_water(b) {
                        break;
                    }
                    let i = idx(x, y as usize, z);
                    self.sky[i] = 15;
                    queue.push(i);
                    y -= 1;
                }
            }
        }
        propagate(&mut self.sky, &mut queue, chunks, true);

        // 2) Luz de bloque: BFS desde cada emisor (Antorcha = 14).
        let mut queue: Vec<usize> = Vec::with_capacity(1 << 10);
        for z in 0..WORLD_SIZE_Z {
            for x in 0..WORLD_SIZE_X {
                for y in 0..WORLD_HEIGHT as i32 {
                    let e = blocks::light_emission(block_at(chunks, x as i32, y, z as i32));
                    if e > 0 {
                        let i = idx(x, y as usize, z);
                        self.block[i] = e;
                        queue.push(i);
                    }
                }
            }
        }
        propagate(&mut self.block, &mut queue, chunks, false);
    }
    /// Recálculo LOCAL tras editar el bloque en `(cx, cy, cz)`
    /// (`World::set`). Pasos:
    /// 1. Vaciar la región (caja de radio [`REGION_RADIUS`]).
    /// 2. Re-sembrar la luz de cielo con un barrido de columnas COMPLETO
    ///    de cada columna que cruza la región (cubre el flujo desde arriba
    ///    y las celdas con vista al cielo dentro de la región).
    /// 3. Sembrar los emisores de luz de una caja ampliada
    ///    (`EMITTER_SCAN_RADIUS`): su luz entra en la región aunque el
    ///    emisor quede fuera de ella.
    /// 4. Sembrar la CÁSCARA (capa de celdas justo fuera de la región) con
    ///    sus valores actuales: son invariantes a la edición (distancia de
    ///    taxicab >= 17 > 15) y arrastran la luz que entra desde fuera.
    /// Después se propaga (BFS) dentro de la región.
    pub fn recompute_region(&mut self, chunks: &[[u8; CHUNK_AREA]], cx: i32, cy: i32, cz: i32) {
        let r = REGION_RADIUS;
        let clamp = |v: i32, hi: i32| v.clamp(0, hi - 1);
        let (x0, x1) = (clamp(cx - r, WORLD_SIZE_X as i32), clamp(cx + r, WORLD_SIZE_X as i32));
        let (y0, y1) = (clamp(cy - r, WORLD_HEIGHT as i32), clamp(cy + r, WORLD_HEIGHT as i32));
        let (z0, z1) = (clamp(cz - r, WORLD_SIZE_Z as i32), clamp(cz + r, WORLD_SIZE_Z as i32));

        // 1) Vaciar la región.
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let i = idx(x as usize, y as usize, z as usize);
                    self.sky[i] = 0;
                    self.block[i] = 0;
                }
            }
        }

        let mut sky_q: Vec<usize> = Vec::with_capacity(1 << 14);
        let mut block_q: Vec<usize> = Vec::with_capacity(1 << 10);

        // 2) Barrido de columnas (completo, de arriba abajo) para las
        //    columnas que cruzan la región. Las celdas dentro de la región
        //    se siembran y encolan; las de fuera quedan en 15 (idempotente)
        //    sin encolar (la cáscara se encarga del flujo desde fuera).
        //    Fase 11: el barrido para también en el agua (las celdas de
        //    agua se iluminan por propagación con atenuación -3, no con
        //    siembra directa).
        for z in z0..=z1 {
            for x in x0..=x1 {
                let mut y = WORLD_HEIGHT as i32 - 1;
                while y >= 0 {
                    let b = block_at(chunks, x, y, z);
                    if blocks::is_opaque(b) || blocks::is_water(b) {
                        break;
                    }
                    let i = idx(x as usize, y as usize, z as usize);
                    self.sky[i] = 15;
                    if (y0..=y1).contains(&y) {
                        sky_q.push(i);
                    }
                    y -= 1;
                }
            }
        }

        // 3) Emisores en la caja ampliada: su luz puede entrar en la
        //    región. Los de fuera de la región ya valían `e` (idempotente).
        let er = EMITTER_SCAN_RADIUS;
        let (ex0, ex1) = (clamp(cx - er, WORLD_SIZE_X as i32), clamp(cx + er, WORLD_SIZE_X as i32));
        let (ey0, ey1) = (clamp(cy - er, WORLD_HEIGHT as i32), clamp(cy + er, WORLD_HEIGHT as i32));
        let (ez0, ez1) = (clamp(cz - er, WORLD_SIZE_Z as i32), clamp(cz + er, WORLD_SIZE_Z as i32));
        for z in ez0..=ez1 {
            for x in ex0..=ex1 {
                for y in ey0..=ey1 {
                    let e = blocks::light_emission(block_at(chunks, x, y, z));
                    if e > 0 {
                        let i = idx(x as usize, y as usize, z as usize);
                        self.block[i] = e;
                        block_q.push(i);
                    }
                }
            }
        }

        // 4) Cáscara: capa de celdas justo fuera de la región (dentro del
        //    mundo). Sus valores actuales son exactos; se encolan para que
        //    la luz entre en la región.
        let shell = |a: i32, b: i32, hi: i32| -> (i32, i32) {
            ((a - 1).max(0), (b + 1).min(hi - 1))
        };
        let (sx0, sx1) = shell(x0, x1, WORLD_SIZE_X as i32);
        let (sy0, sy1) = shell(y0, y1, WORLD_HEIGHT as i32);
        let (sz0, sz1) = shell(z0, z1, WORLD_SIZE_Z as i32);
        for z in sz0..=sz1 {
            for x in sx0..=sx1 {
                for y in sy0..=sy1 {
                    let inside = (x0..=x1).contains(&x)
                        && (y0..=y1).contains(&y)
                        && (z0..=z1).contains(&z);
                    if inside {
                        continue;
                    }
                    let i = idx(x as usize, y as usize, z as usize);
                    if self.sky[i] > 0 {
                        sky_q.push(i);
                    }
                    if self.block[i] > 0 {
                        block_q.push(i);
                    }
                }
            }
        }

        propagate(&mut self.sky, &mut sky_q, chunks, true);
        propagate(&mut self.block, &mut block_q, chunks, false);
    }
}

/// Propagación BFS de un plano de luz desde las celdas sembradas en
/// `queue`. Reglas (wiki Light): solo atraviesa bloques NO opacos; la luz
/// de cielo baja SIN atenuación hacia abajo y con -1 en las demás
/// direcciones; la luz de bloque baja -1 en todas. Una celda se
/// actualiza y reencola solo si recibe un nivel MAYOR (relajación
/// monótona: cada celda se procesa como mucho unas pocas veces).
fn propagate(plane: &mut Vec<u8>, queue: &mut Vec<usize>, chunks: &[[u8; CHUNK_AREA]], is_sky: bool) {
    let plane_yz = WORLD_SIZE_X * WORLD_SIZE_Z;
    let mut head = 0usize;
    while head < queue.len() {
        let i = queue[head];
        head += 1;
        let v = plane[i];
        if v == 0 {
            continue;
        }
        let y = i / plane_yz;
        let rem = i % plane_yz;
        let z = rem / WORLD_SIZE_X;
        let x = rem % WORLD_SIZE_X;
        for &(dx, dy, dz) in &DIRS {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            let nz = z as i32 + dz;
            if nx < 0
                || ny < 0
                || nz < 0
                || nx >= WORLD_SIZE_X as i32
                || ny >= WORLD_HEIGHT as i32
                || nz >= WORLD_SIZE_Z as i32
            {
                continue;
            }
            let dest = block_at(chunks, nx, ny, nz);
            if blocks::blocks_light(dest) {
                continue;
            }
            // La luz de cielo no atenúa hacia abajo; el resto, -1.
            // Fase 11 (wiki Water 2011): el agua atenúa la luz -3 por
            // celda en CUALQUIER dirección (incluso la luz de cielo que
            // baja: bajo el agua la luz cae rápido y el fondo del océano
            // queda oscuro a profundidades medias).
            let drop = if blocks::is_water(dest) {
                3
            } else if blocks::is_leaves(dest) {
                1
            } else if is_sky && dy < 0 {
                0
            } else {
                1
            };
            let cand = v.saturating_sub(drop);
            if cand == 0 {
                continue;
            }
            let j = idx(nx as usize, ny as usize, nz as usize);
            if plane[j] < cand {
                plane[j] = cand;
                queue.push(j);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{World, WORLD_SEED};

    /// Mundo de prueba con una sala plana determinista: cimiento de piedra
    /// de y=0 a y=20, aire de y=21 hasta el techo del mundo, en la caja
    /// [40..50) × [40..50) (escritura cruda + recálculo completo al final:
    /// rápido y sin depender del terreno original).
    fn flat_world() -> World {
        let mut w = World::new(WORLD_SEED);
        for x in 40..50 {
            for z in 40..50 {
                for y in 0..=20 {
                    w.set_raw(x, y, z, blocks::STONE);
                }
                for y in 21..WORLD_HEIGHT as i32 {
                    w.set_raw(x, y, z, blocks::AIR);
                }
            }
        }
        w.relight_full();
        w
    }

    #[test]
    fn leaves_let_sky_light_through_softly() {
        // Copa de hojas 7×7 sobre el suelo: bajo ella debe quedar sombra
        // suave (luz 14), no oscuridad por propagación lateral.
        let mut w = flat_world();
        for x in 42..=48 {
            for z in 42..=48 {
                w.set_raw(x, 24, z, blocks::OAK_LEAVES);
            }
        }
        w.relight_full();
        assert_eq!(w.sky_light_at(45, 24, 45), 14, "la hoja atenúa 1");
        assert!(w.sky_light_at(45, 21, 45) >= 13, "suelo bajo la copa iluminado");
        assert!(!w.open_to_sky(45, 21, 45), "bajo la copa no es cielo abierto");
        assert!(w.open_to_sky(41, 21, 41));
        // Bloque opaco normal: sigue bloqueando la luz de cielo directa.
        for x in 42..=48 {
            for z in 42..=48 {
                w.set_raw(x, 24, z, blocks::STONE);
            }
        }
        w.relight_full();
        assert!(w.sky_light_at(45, 21, 45) < 13);
    }

    #[test]
    fn torch_is_the_only_block_light_source() {
        // wiki Torch: "Luminous: Yes (14)"; en 1.0 nada más emite.
        assert_eq!(blocks::light_emission(blocks::TORCH), 14);
        assert_eq!(blocks::light_emission(blocks::STONE), 0);
        assert_eq!(blocks::light_emission(blocks::AIR), 0);
        assert_eq!(blocks::light_emission(blocks::BED), 0);
    }

    #[test]
    fn sky_light_columns() {
        let w = flat_world();
        // Aire abierto con vista al cielo: 15.
        assert_eq!(w.light.sky_at(45, 25, 45), 15);
        // Justo encima del suelo: la luz de cielo baja SIN atenuación.
        assert_eq!(w.light.sky_at(45, 21, 45), 15);
        // Debajo del suelo (opaco): 0 (la piedra bloquea).
        assert_eq!(w.light.sky_at(45, 19, 45), 0);
        // Fuera del mundo: arriba y en horizontal = cielo (15); abajo = 0.
        assert_eq!(w.light.sky_at(45, WORLD_HEIGHT as i32 + 5, 45), 15);
        assert_eq!(w.light.sky_at(-3, 25, 45), 15);
        assert_eq!(w.light.sky_at(45, -1, 45), 0);
        assert_eq!(w.light.block_at_light(-3, 25, 45), 0);
    }

    #[test]
    fn overhang_shadows_and_glass_passes_light() {
        let mut w = flat_world();
        // Techo (y=22) salvo en la entrada x=49...40: el interior y=21 no
        // ve el cielo; la luz entra por el borde abierto x=49.
        for x in 40..49 {
            for z in 40..50 {
                w.set_raw(x, 22, z, blocks::STONE);
            }
        }
        w.relight_full();
        // Celda con vista al cielo en el borde del techo: 15.
        assert_eq!(w.light.sky_at(49, 21, 45), 15);
        // Una bloque hacia dentro: -1 (propagación horizontal).
        assert_eq!(w.light.sky_at(48, 21, 45), 14);
        // ...y sigue atenuando hacia el fondo de la cueva.
        assert_eq!(w.light.sky_at(45, 21, 45), 11);
        // Cristal en el techo: la luz de cielo lo atraviesa SIN atenuar.
        w.set_raw(45, 22, 45, blocks::GLASS);
        w.relight_full();
        assert_eq!(w.light.sky_at(45, 22, 45), 15);
        assert_eq!(w.light.sky_at(45, 21, 45), 15);
    }

    #[test]
    fn torch_block_light_fades_by_one_per_block() {
        let mut w = flat_world();
        w.set_raw(45, 21, 45, blocks::TORCH);
        w.relight_full();
        // La antorcha emite 14 (wiki Torch) y atenúa -1 por bloque.
        assert_eq!(w.light.block_at_light(45, 21, 45), 14);
        assert_eq!(w.light.block_at_light(46, 21, 45), 13);
        assert_eq!(w.light.block_at_light(50, 21, 45), 9);
        assert_eq!(w.light.block_at_light(58, 21, 45), 1);
        assert_eq!(w.light.block_at_light(59, 21, 45), 0, "alcance 14 blocks");
        // Al romperla, la luz de bloque desaparece.
        w.set_raw(45, 21, 45, blocks::AIR);
        w.relight_full();
        assert_eq!(w.light.block_at_light(46, 21, 45), 0);
    }

    #[test]
    fn final_light_combines_internal_sky_and_block_light() {
        let w = flat_world();
        // Aire abierto: la luz final es la interna (wiki Light).
        assert_eq!(w.light.final_light(45, 25, 45, 15), 15);
        assert_eq!(w.light.final_light(45, 25, 45, 4), 4);
        // Bajo techo (sky geométrica 14): de noche internal = 4 - 1 = 3.
        let mut w2 = flat_world();
        for x in 40..49 {
            for z in 40..50 {
                w2.set_raw(x, 22, z, blocks::STONE);
            }
        }
        w2.relight_full();
        assert_eq!(w2.light.sky_at(48, 21, 45), 14);
        assert_eq!(w2.light.final_light(48, 21, 45, 4), 3);
        // Subterráneo (sky 0): oscuridad total aunque sea mediodía.
        assert_eq!(w.light.final_light(45, 19, 45, 15), 0);
        // La luz de bloque manda sobre la interna baja.
        let mut w3 = flat_world();
        w3.set_raw(45, 21, 45, blocks::TORCH);
        w3.relight_full();
        assert_eq!(w3.light.final_light(46, 21, 45, 0), 13);
        assert_eq!(w3.light.final_light(46, 21, 45, 4), 13);
    }

    #[test]
    fn region_recompute_matches_full_recompute() {
        // La edición con recálculo local (World::set) debe dejar el mundo
        // con la MISMA luz que un recálculo completo (la cáscara de la
        // región es invariante a la edición: distancia >= 17 > 15).
        let mut w = World::new(WORLD_SEED);
        // Ediciones en zonas distintas (una con antorcha, otra con cristal).
        w.set(96, 25, 96, blocks::TORCH);
        w.set(93, 24, 99, blocks::GLASS);
        w.set(100, 26, 90, blocks::AIR);
        let sky_region = w.light.sky.clone();
        let block_region = w.light.block.clone();
        w.relight_full();
        assert_eq!(w.light.sky, sky_region, "luz de cielo: región == completa");
        assert_eq!(w.light.block, block_region, "luz de bloque: región == completa");
    }

    #[test]
    fn region_recompute_after_torch_removal() {
        // Colocar y romper una antorcha con recálculo regional deja el
        // mundo igual que sin ella (ni luz de bloque residua).
        let mut w = World::new(WORLD_SEED);
        let h = w.height_at(80, 80);
        let y = h + 1;
        w.set(80, y, 80, blocks::TORCH);
        w.set(80, y, 80, blocks::AIR);
        let base = World::new(WORLD_SEED);
        assert_eq!(w.light.sky, base.light.sky);
        assert_eq!(w.light.block, base.light.block);
    }

    #[test]
    fn water_attenuates_sky_light_by_three() {
        // Fase 11 (wiki Water 2011): la luz baja -3 por celda de agua en
        // cualquier dirección. Piscina grande (20x20) para que la luz
        // lateral no llegue al centro: el gradiente vertical es
        // 15 (aire) -> 12 -> 9 -> 6 -> 3 -> 0.
        let mut w = World::new(WORLD_SEED);
        // Suelo de piedra amplio (x,z en 30..70, y=0..20) y aire encima.
        for x in 30..70 {
            for z in 30..70 {
                for y in 0..=20 {
                    w.set_raw(x, y, z, blocks::STONE);
                }
                for y in 21..WORLD_HEIGHT as i32 {
                    w.set_raw(x, y, z, blocks::AIR);
                }
            }
        }
        // Piscina de agua 20x20 (x,z en 40..60) de y=21 a y=28.
        for x in 40..60 {
            for z in 40..60 {
                for y in 21..=28 {
                    w.set_raw(x, y, z, blocks::water_id(0));
                }
            }
        }
        w.relight_full();
        // Aire sobre la superficie: 15.
        assert_eq!(w.light.sky_at(50, 29, 50), 15);
        // Superficie del agua: 15 - 3 = 12; gradiente -3 por celda.
        assert_eq!(w.light.sky_at(50, 28, 50), 12, "superficie del agua");
        assert_eq!(w.light.sky_at(50, 27, 50), 9);
        assert_eq!(w.light.sky_at(50, 26, 50), 6);
        assert_eq!(w.light.sky_at(50, 25, 50), 3);
        assert_eq!(w.light.sky_at(50, 24, 50), 0, "fondo oscuro");
        assert_eq!(w.light.sky_at(50, 21, 50), 0);
        // La luz de cielo NO se siembra directamente en el agua.
        assert!(w.light.sky_at(50, 28, 50) < 15);
    }
}

