//! Generación procedural del atlas de texturas (16x16 px por bloque) con el
//! estilo pixel-art clásico de Minecraft. Se generan como RGBA en memoria y se
//! suben a una `Texture2D`. No se incluye ningún asset con derechos de autor:
//! son texturas originales inspiradas en la estética del juego.

use macroquad::miniquad::FilterMode;
use macroquad::texture::{Image, Texture2D};

use crate::blocks::tile;

/// Tamaño en píxeles de cada tile de textura.
pub const TILE: u16 = 16;
/// Columnas del atlas.
pub const ATLAS_COLS: u16 = 4;
/// Filas del atlas (Fase 18A: 4x24 = 96 huecos para los 95 tiles
/// definidos — la 16C añadió los tiles 71-79 de hongos/melón (filas
/// 18-19), la 16F los tiles 80-81 de nieve (fila 20), la 17B los
/// 82-83 del jukebox y la 18A los 84-94 de agricultura (hierva alta,
/// farmland seca/húmeda y las 8 etapas del trigo: filas 21-23)).
/// Fase 18B: +2 tiles del pastel (95-96, filas 23-24) — ATLAS_ROWS
/// 24→25 (4×25 = 100 huecos para 97 tiles).
/// Fase 19: +6 tiles de decoración (97-102: rosa, diente de León,
/// topo/lado/cara de calabaza y cara del Jack-O-Lantern — fila 24) —
/// ATLAS_ROWS 25→26 (4×26 = 104 huecos para 103 tiles).
/// Fase 20: +2 tiles de barreras (103 valla de madera, 104 barras de
/// hierro — filas 25-26) — ATLAS_ROWS 26→27 (4×27 = 108 huecos para
/// 105 tiles). El GLASS PANE reutiliza tile::GLASS (wiki: «same
/// texture as Glass»).
/// Fase 21A: +1 tile de escalera (105 — fila 26) — ATLAS_ROWS sigue en
/// 27 (capacidad 108 ≥ 106 tiles). Fase 21B: +2 tiles (106 trampilla,
/// 107 portón — fila 26) — ATLAS_ROWS sigue en 27 (capacidad 108 =
/// tile::COUNT 108 — QUEDA LLENA). Fase 22A: +3 tiles del cactus
/// (108 lateral, 109 superior, 110 inferior — wiki Cactus_2011: «one
/// texture put on all vertical sides of the block, with another on
/// top, and a third on the bottom») — ATLAS_ROWS 27→28 (4×28 = 112
/// huecos para 111 tiles). Fase 22B: +15 tiles de lana de colores
/// (111-125 — wiki Wool_2011 data 1-15) — ATLAS_ROWS 28→32 (4×32 =
/// 128 huecos para 126 tiles).
pub const ATLAS_ROWS: u16 = 36;
/// Anchura del atlas en píxeles.
pub const ATLAS_W: u16 = ATLAS_COLS * TILE; // 64
/// Altura del atlas en píxeles.
pub const ATLAS_H: u16 = ATLAS_ROWS * TILE; // 576

/// Pequeño PRNG determinista (splitmix64) para texturas reproducibles.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed.wrapping_add(0x9e37_79b9_7f4a_7c15))
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    /// Entero en [lo, hi] (inclusivo).
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        let span = (hi - lo + 1) as u64;
        lo + (self.next_u64() % span) as i32
    }
    /// Float en [0, 1).
    fn f01(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32)
    }
}

/// Origen (en píxeles) de un tile dentro del atlas.
#[inline]
fn tile_origin(index: usize) -> (u16, u16) {
    debug_assert!(index < tile::COUNT, "índice de tile fuera del atlas");
    let col = (index as u16) % ATLAS_COLS;
    let row = (index as u16) / ATLAS_COLS;
    (col * TILE, row * TILE)
}

/// Escribe un píxel RGBA dentro del tile `index` del atlas.
#[inline]
fn set_px(buf: &mut [u8], index: usize, x: u16, y: u16, c: [u8; 4]) {
    let (ox, oy) = tile_origin(index);
    let px = ox + x;
    let py = oy + y;
    if px >= ATLAS_W || py >= ATLAS_H {
        return;
    }
    let i = ((py as usize) * (ATLAS_W as usize) + (px as usize)) * 4;
    buf[i..i + 4].copy_from_slice(&c);
}

#[inline]
fn clamp255(v: i32) -> u8 {
    if v < 0 {
        0
    } else if v > 255 {
        255
    } else {
        v as u8
    }
}

/// Rellena un tile con un color base + ruido por píxel.
fn noise_tile(buf: &mut [u8], index: usize, base: [u8; 3], delta: i32, seed: u64) {
    let mut rng = Rng::new(seed);
    for y in 0..TILE {
        for x in 0..TILE {
            let r = clamp255(base[0] as i32 + rng.range(-delta, delta));
            let g = clamp255(base[1] as i32 + rng.range(-delta, delta));
            let b = clamp255(base[2] as i32 + rng.range(-delta, delta));
            set_px(buf, index, x, y, [r, g, b, 255]);
        }
    }
}

/// Añade manchas más oscuras sobre un tile ya relleno.
fn speckle_dark(buf: &mut [u8], index: usize, amount: i32, count: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    let (ox, oy) = tile_origin(index);
    for _ in 0..count {
        let x = rng.range(0, TILE as i32 - 1) as u16;
        let y = rng.range(0, TILE as i32 - 1) as u16;
        let i = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
        for k in 0..3 {
            buf[i + k] = clamp255(buf[i + k] as i32 - amount);
        }
    }
}

/// Píxeles RGBA (16x16, fila-mayor) del tile de fluido `index` en el
/// frame de animación `frame` (0..=3). Fase 11 (wiki Water/Lava: las
/// texturas de agua y lava se animaron desde el update del cliente del
/// 0.0.19a, "Lava's texture became animated" / "adding animation"):
/// recreación ORIGINAL en el estilo pixel-art del juego — el agua lleva
/// bandas de olas que se desplazan por frame; la lava, manchas brillantes
/// que burbujean. La agua es SEMITRANSPARENTE (alpha < 255: wiki Water
/// "transparent=Partial"); la lava es opaca ("you cannot see through lava
/// from outside"). Función pura: testeable sin OpenGL y reutilizada por
/// la animación del atlas en ejecución (`Texture2D::update_part`).
pub fn fluid_tile_pixels(index: usize, frame: u8) -> Vec<u8> {
    let mut out = vec![0u8; (TILE as usize) * (TILE as usize) * 4];
    let water = index == tile::WATER_FLOW || index == tile::WATER_STILL;
    let flowing = index == tile::WATER_FLOW || index == tile::LAVA_FLOW;
    // Las fuentes (still) no se animan: frame fijo en 0.
    let f = if flowing { (frame % 4) as i32 } else { 0 };
    let mut rng = Rng::new(if water { 901 } else { 903 });
    for y in 0..TILE {
        for x in 0..TILE {
            let mut c = if water {
                // Agua: azul con ruido suave + bandas de ola horizontales
                // que se desplazan con el frame (fase = y + frame).
                let phase = (y as i32 + f) % 8;
                let mut r = 48i32;
                let mut g = 98i32;
                let mut b = 210i32;
                if phase == 0 {
                    r += 14;
                    g += 18;
                    b += 16;
                } else if phase == 4 {
                    r -= 10;
                    g -= 12;
                    b -= 14;
                }
                // chispas de brillo dispersas
                if rng.f01() < 0.06 {
                    r += 26;
                    g += 24;
                    b += 18;
                }
                [r, g, b, 188]
            } else {
                // Lava: naranja oscuro con ruido + costras oscuras fijas.
                let mut r = 196i32;
                let mut g = 74i32;
                let mut b = 12i32;
                if rng.f01() < 0.10 {
                    r -= 52;
                    g -= 26;
                    b -= 4;
                } else if rng.f01() < 0.08 {
                    r += 34;
                    g += 22;
                }
                [r, g, b, 255]
            };
            if !water {
                // Manchas brillantes de lava que burbujean con el frame:
                // 5 blobs 2x2 en posiciones deterministas por frame.
                let (xi, yi) = (x as i32, y as i32);
                for k in 0..5i32 {
                    let cx = (k * 5 + 2 + f * 3) % 14 + 1;
                    let cy = (k * 7 + 5 - f * 2).rem_euclid(14) + 1;
                    if xi >= cx && xi < cx + 2 && yi >= cy && yi < cy + 2 {
                        c = [255, 176, 48, 255];
                    }
                }
            }
            let i = ((y as usize) * (TILE as usize) + (x as usize)) * 4;
            out[i..i + 4].copy_from_slice(&[
                clamp255(c[0]),
                clamp255(c[1]),
                clamp255(c[2]),
                clamp255(c[3]),
            ]);
        }
    }
    out
}

/// Vuelca los píxeles de [`fluid_tile_pixels`] en el tile `index` del
/// buffer del atlas (para la generación inicial y la animación).
fn blit_fluid_tile(buf: &mut [u8], index: usize, frame: u8) {
    let px = fluid_tile_pixels(index, frame);
    let (ox, oy) = tile_origin(index);
    for y in 0..TILE {
        for x in 0..TILE {
            let si = ((y as usize) * (TILE as usize) + (x as usize)) * 4;
            let di = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            buf[di..di + 4].copy_from_slice(&px[si..si + 4]);
        }
    }
}

/// Fase 11: actualiza EN VIVO el tile de fluido `index` de la textura del
/// atlas con el frame de animación `frame` (0..=3). Todas las mallas de
/// chunk comparten la misma `Texture2D` del atlas, así que la animación es
/// global y NO requiere reconstruir mallas (`Texture2D::update_part` de
/// macroquad sube solo los 16x16 píxeles del tile).
pub fn update_fluid_tile(tex: &Texture2D, index: usize, frame: u8) {
    let (ox, oy) = tile_origin(index);
    let img = Image {
        bytes: fluid_tile_pixels(index, frame),
        width: TILE,
        height: TILE,
    };
    tex.update_part(&img, ox as i32, oy as i32, TILE as i32, TILE as i32);
}

/// Fase 13A (wiki Fire): píxeles RGBA 16x16 del tile de fuego para el
/// frame de animación `frame` (0..=3). Llamas procedurales sobre fondo
/// transparente: base rojo oscuro -> naranja -> amarillo -> puntas
/// brillantes, con lenguas de fuego parpadeantes (semilla por frame).
/// Recreación original en la estética pixel-art de 1.0 (sin assets con
/// copyright); la wiki pide "animated face on all four sides".
pub fn fire_tile_pixels(frame: u8) -> Vec<u8> {
    let mut out = vec![0u8; (TILE as usize) * (TILE as usize) * 4];
    let f = (frame % 4) as i32;
    let mut rng = Rng::new(911 + frame as u64);
    // Altura base de la llama por columna (variedad suave entre frames).
    let mut heights = [0i32; TILE as usize];
    let mut h = 6 + rng.range(-1, 2);
    for x in 0..TILE as usize {
        h += rng.range(-1, 2);
        h = h.clamp(4, 9);
        heights[x] = h + (f + x as i32) % 2; // ondulación por frame
    }
    for y in 0..TILE {
        for x in 0..TILE as usize {
            let from_bottom = (TILE - 1 - y) as i32; // 0 = fila inferior
            let base = heights[x];
            let lit = if from_bottom < base {
                true
            } else if from_bottom < base + 5 {
                // Lengua parpadeante: más densa hacia el centro.
                let center = if (5..=10).contains(&x) { 0.22 } else { 0.0 };
                let falloff = 0.6 - (from_bottom - base) as f32 * 0.09;
                rng.f01() < falloff + center
            } else {
                false
            };
            if !lit {
                continue;
            }
            // Color por altura: base -> punta.
            let t = from_bottom as f32 / 13.0;
            let (r, g, b) = if t < 0.22 {
                (158, 38, 6)
            } else if t < 0.45 {
                (222, 96, 12)
            } else if t < 0.72 {
                (250, 172, 32)
            } else {
                (255, 236, 112)
            };
            let v = rng.range(-10, 10);
            let i = ((y as usize) * (TILE as usize) + x) * 4;
            out[i] = clamp255(r + v);
            out[i + 1] = clamp255(g + v);
            out[i + 2] = clamp255(b + v / 2);
            out[i + 3] = 255;
        }
    }
    out
}

/// Fase 13A: igual que [`update_fluid_tile`] pero para el tile de fuego
/// (mismo mecanismo: `update_part` sube solo los 16x16 píxeles).
pub fn update_fire_tile(tex: &Texture2D, index: usize, frame: u8) {
    let (ox, oy) = tile_origin(index);
    let img = Image {
        bytes: fire_tile_pixels(frame),
        width: TILE,
        height: TILE,
    };
    tex.update_part(&img, ox as i32, oy as i32, TILE as i32, TILE as i32);
}

/// Vuelca los píxeles de [`fire_tile_pixels`] en el tile `index` del
/// buffer del atlas (generación inicial; la animación usa
/// `update_fire_tile`).
fn blit_fire_tile(buf: &mut [u8], index: usize, frame: u8) {
    let px = fire_tile_pixels(frame);
    let (ox, oy) = tile_origin(index);
    for y in 0..TILE {
        for x in 0..TILE {
            let si = ((y as usize) * (TILE as usize) + (x as usize)) * 4;
            let di = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            buf[di..di + 4].copy_from_slice(&px[si..si + 4]);
        }
    }
}

/// Fase 13B (wiki Nether Portal): tile 16×16 del vórtice púrpura con 4
/// fotogramas de animación ("The purple, indestructable, transparent,
/// vortex animated block that fills in the Nether Portal"). Espiral
/// determinista de dos brazos que ROTAN 90° por fotograma
/// (`sin(2a + 1.15r − fase)`) + ruido determinista por píxel + viñeta
/// que oscurece el borde (el vórtice es más denso en el centro).
/// Paleta: base oscura → púrpura medio → púrpura brillante →
/// realce. Mismo mecanismo de animación in-place que el fuego
/// ([`update_portal_tile`]).
pub fn portal_tile_pixels(frame: u8) -> Vec<u8> {
    let mut out = vec![0u8; (TILE as usize) * (TILE as usize) * 4];
    let f = (frame % 4) as f32;
    let mut rng = Rng::new(1300 + frame as u64);
    let phase = f * (std::f32::consts::PI / 2.0); // rotación por frame
    for y in 0..TILE {
        for x in 0..TILE as usize {
            let dx = x as f32 + 0.5 - 8.0;
            let dy = y as f32 + 0.5 - 8.0;
            let r = (dx * dx + dy * dy).sqrt();
            let a = dy.atan2(dx);
            let wave = (2.0 * a + 1.15 * r - phase).sin();
            let t = (wave + 1.0) * 0.5; // [0,1]
            let (br, bg, bb) = if t < 0.30 {
                (26, 8, 52) // base oscura
            } else if t < 0.55 {
                (86, 30, 138) // púrpura medio
            } else if t < 0.80 {
                (150, 70, 212) // púrpura brillante
            } else {
                (214, 156, 255) // realce
            };
            // Viñeta: el borde del tile es más oscuro.
            let vig = if r > 9.8 { 0.62 } else if r > 8.0 { 0.80 } else { 1.0 };
            let v = rng.f01() * 18.0 - 9.0; // ruido determinista ±9
            let i = ((y as usize) * (TILE as usize) + x) * 4;
            out[i] = clamp255((br as f32 * vig + v) as i32);
            out[i + 1] = clamp255((bg as f32 * vig + v) as i32);
            out[i + 2] = clamp255((bb as f32 * vig + v / 2.0) as i32);
            out[i + 3] = 255;
        }
    }
    out
}

/// Fase 13B: igual que [`update_fire_tile`] pero para el tile del
/// vórtice (mismo mecanismo: `update_part` sube solo los 16×16 px).
pub fn update_portal_tile(tex: &Texture2D, index: usize, frame: u8) {
    let (ox, oy) = tile_origin(index);
    let img = Image {
        bytes: portal_tile_pixels(frame),
        width: TILE,
        height: TILE,
    };
    tex.update_part(&img, ox as i32, oy as i32, TILE as i32, TILE as i32);
}

/// Vuelca los píxeles de [`portal_tile_pixels`] en el tile `index` del
/// buffer del atlas (generación inicial; la animación usa
/// `update_portal_tile`).
fn blit_portal_tile(buf: &mut [u8], index: usize, frame: u8) {
    let px = portal_tile_pixels(frame);
    let (ox, oy) = tile_origin(index);
    for y in 0..TILE {
        for x in 0..TILE {
            let si = ((y as usize) * (TILE as usize) + (x as usize)) * 4;
            let di = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            buf[di..di + 4].copy_from_slice(&px[si..si + 4]);
        }
    }
}

/// Rellena un tile con el patrón de tablones de roble (juntas horizontales
/// cada 4 px + juntas verticales aleatorias). Base de varios bloques de la
/// Fase 5 (mesa de trabajo, cofre).
fn planks_tile(buf: &mut [u8], index: usize, seed: u64) {
    let mut rng = Rng::new(seed);
    for y in 0..TILE {
        let plank = y / 4; // 0..3
        let seam = y % 4 == 0;
        let base_shift = plank as i32 * 4 - 6;
        for x in 0..TILE {
            let mut r = 184 + base_shift + rng.range(-6, 6);
            let mut g = 148 + base_shift + rng.range(-6, 6);
            let mut b = 95 + base_shift / 2 + rng.range(-6, 6);
            if seam {
                r -= 45;
                g -= 40;
                b -= 30;
            } else if rng.f01() < 0.06 {
                // junta vertical aleatoria (extremo de tablón)
                r -= 30;
                g -= 26;
                b -= 18;
            }
            set_px(
                buf,
                index,
                x,
                y,
                [clamp255(r), clamp255(g), clamp255(b), 255],
            );
        }
    }
}

/// Fase 22B (ROADMAP 22B §2): tile de LANA DE COLOR — el MISMO
/// patrón que la lana blanca (ruido suave + mechones brillantes con
/// sombra + esquinas grisáceas) teñido por `base` (el color del
/// tinte que la tiñe — wiki Dye_2011). Recreación pixel-art
/// ORIGINAL; `seed` propio por color.
fn wool_tile(buf: &mut [u8], index: usize, base: [u8; 3], seed: u64) {
    let [r, g, b] = base;
    noise_tile(buf, index, base, 8, seed);
    let light = [
        r.saturating_add(28),
        g.saturating_add(28),
        b.saturating_add(28),
        255,
    ];
    let mid = [
        r.saturating_add(12),
        g.saturating_add(12),
        b.saturating_add(12),
        255,
    ];
    let shade = [
        r.saturating_sub(34),
        g.saturating_sub(34),
        b.saturating_sub(34),
        255,
    ];
    let mut rng = Rng::new(seed + 1);
    // Mechones: pares de píxeles brillantes con sombra debajo (como
    // la lana blanca, tiles 311/312 — mismo lenguaje visual).
    for _ in 0..14 {
        let x = rng.range(1, TILE as i32 - 2) as u16;
        let y = rng.range(1, TILE as i32 - 2) as u16;
        set_px(buf, index, x, y, light);
        set_px(buf, index, x + 1, y, mid);
        if y + 1 < TILE {
            set_px(buf, index, x, y + 1, shade);
        }
    }
    // Bordes suavizados (lana "esponjosa"): esquinas más oscuras.
    for &(x, y) in &[(0, 0), (15, 0), (0, 15), (15, 15)] {
        set_px(buf, index, x, y, shade);
    }
}

/// Genera todos los tiles y devuelve el buffer RGBA del atlas.
fn generate_atlas() -> Vec<u8> {
    let mut buf = vec![0u8; (ATLAS_W as usize) * (ATLAS_H as usize) * 4];
    // Inicializar todo a magenta: si algún tile queda sin cubrir, se detecta.
    for px in buf.chunks_mut(4) {
        px[0] = 255;
        px[1] = 0;
        px[2] = 255;
        px[3] = 255;
    }

    // -- Dirt --
    noise_tile(&mut buf, tile::DIRT, [121, 85, 58], 14, 11);
    speckle_dark(&mut buf, tile::DIRT, 20, 18, 12);

    // -- Grass top --
    noise_tile(&mut buf, tile::GRASS_TOP, [112, 176, 66], 13, 21);
    speckle_dark(&mut buf, tile::GRASS_TOP, 18, 14, 22);

    // -- Grass side: tierra con una franja de hierba irregular arriba --
    {
        let mut rng = Rng::new(31);
        for x in 0..TILE {
            let grass_depth = 3 + rng.range(0, 2); // 3..4 px de hierba
            for y in 0..TILE {
                let c = if (y as i32) < grass_depth {
                    [
                        clamp255(112 + rng.range(-13, 13)),
                        clamp255(176 + rng.range(-13, 13)),
                        clamp255(66 + rng.range(-13, 13)),
                        255,
                    ]
                } else {
                    [
                        clamp255(121 + rng.range(-14, 14)),
                        clamp255(85 + rng.range(-14, 14)),
                        clamp255(58 + rng.range(-14, 14)),
                        255,
                    ]
                };
                set_px(&mut buf, tile::GRASS_SIDE, x, y, c);
            }
        }
    }

    // -- Stone --
    noise_tile(&mut buf, tile::STONE, [125, 125, 125], 11, 41);
    speckle_dark(&mut buf, tile::STONE, 16, 12, 42);

    // -- Cobblestone: piedras con juntas oscuras --
    {
        noise_tile(&mut buf, tile::COBBLESTONE, [122, 122, 122], 10, 52);
        let mut rng = Rng::new(53);
        let (ox, oy) = tile_origin(tile::COBBLESTONE);
        for _ in 0..26 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            let shade = rng.range(-30, 25);
            let i = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            for k in 0..3 {
                buf[i + k] = clamp255(buf[i + k] as i32 + shade);
            }
        }
        // junta horizontal a mitad
        for x in 0..TILE {
            let i = (((oy + 8) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            for k in 0..3 {
                buf[i + k] = clamp255(buf[i + k] as i32 - 35);
            }
        }
    }

    // -- Oak planks: tablones horizontales con juntas --
    planks_tile(&mut buf, tile::OAK_PLANKS, 61);

    // -- Oak log side: corteza con vetas verticales --
    {
        let mut rng = Rng::new(71);
        for x in 0..TILE {
            let col_shift = rng.range(-10, 10);
            for y in 0..TILE {
                let mut r = 102 + col_shift + rng.range(-5, 5);
                let mut g = 81 + col_shift + rng.range(-5, 5);
                let mut b = 50 + col_shift / 2 + rng.range(-5, 5);
                if rng.f01() < 0.12 {
                    r -= 22;
                    g -= 18;
                    b -= 12;
                }
                set_px(
                    &mut buf,
                    tile::OAK_LOG_SIDE,
                    x,
                    y,
                    [clamp255(r), clamp255(g), clamp255(b), 255],
                );
            }
        }
    }

    // -- Oak log top: anillos concéntricos --
    {
        let cx = 7.5f32;
        let cy = 7.5f32;
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let ring = (d as i32) % 3;
                let mut r = 160;
                let mut g = 130;
                let mut b = 85;
                if ring == 0 {
                    r -= 35;
                    g -= 30;
                    b -= 20;
                } else if ring == 2 {
                    r += 12;
                    g += 10;
                    b += 6;
                }
                if d < 1.5 {
                    r += 25;
                    g += 22;
                    b += 15;
                }
                set_px(
                    &mut buf,
                    tile::OAK_LOG_TOP,
                    x,
                    y,
                    [clamp255(r), clamp255(g), clamp255(b), 255],
                );
            }
        }
    }

    // -- Oak leaves: verde con manchas oscuras (opaco) --
    noise_tile(&mut buf, tile::OAK_LEAVES, [72, 138, 52], 16, 81);
    speckle_dark(&mut buf, tile::OAK_LEAVES, 26, 26, 82);

    // -- Sand --
    noise_tile(&mut buf, tile::SAND, [219, 211, 160], 9, 91);
    speckle_dark(&mut buf, tile::SAND, 12, 10, 92);

    // -- Gravel: guijarros --
    noise_tile(&mut buf, tile::GRAVEL, [136, 126, 126], 18, 101);
    speckle_dark(&mut buf, tile::GRAVEL, 28, 22, 102);

    // -- Glass: marco claro, interior casi transparente, brillo diagonal --
    {
        for y in 0..TILE {
            for x in 0..TILE {
                let border = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
                let c = if border {
                    [205, 214, 222, 255]
                } else {
                    [170, 200, 220, 34]
                };
                set_px(&mut buf, tile::GLASS, x, y, c);
            }
        }
        for k in 3..9u16 {
            set_px(
                &mut buf,
                tile::GLASS,
                k,
                k.saturating_sub(2),
                [230, 240, 248, 150],
            );
            set_px(
                &mut buf,
                tile::GLASS,
                k.saturating_sub(2),
                k,
                [230, 240, 248, 150],
            );
        }
    }

    // -- Bedrock: gris caótico de alto contraste --
    {
        let mut rng = Rng::new(111);
        for y in 0..TILE {
            for x in 0..TILE {
                let v = rng.range(0, 3);
                let base = match v {
                    0 => 50,
                    1 => 85,
                    2 => 110,
                    _ => 70,
                };
                let n = clamp255(base + rng.range(-8, 8));
                set_px(&mut buf, tile::BEDROCK, x, y, [n, n, n, 255]);
            }
        }
    }

    // -- Ores: base de piedra + manchas del mineral --
    fn ore_tile(buf: &mut [u8], index: usize, ore: [u8; 3], seed: u64) {
        // piedra de base generada directamente en este tile (no toca STONE)
        noise_tile(buf, index, [125, 125, 125], 11, seed);
        let mut rng = Rng::new(seed + 7);
        for _ in 0..5 {
            let cx = rng.range(2, TILE as i32 - 3) as i32;
            let cy = rng.range(2, TILE as i32 - 3) as i32;
            let offsets = [
                (0i32, 0i32),
                (1, 0),
                (0, 1),
                (1, 1),
                (-1, 0),
                (0, -1),
            ];
            for &(dx, dy) in &offsets {
                let x = (cx + dx).clamp(1, TILE as i32 - 2) as u16;
                let y = (cy + dy).clamp(1, TILE as i32 - 2) as u16;
                let j = rng.range(-12, 12);
                set_px(
                    buf,
                    index,
                    x,
                    y,
                    [
                        clamp255(ore[0] as i32 + j),
                        clamp255(ore[1] as i32 + j),
                        clamp255(ore[2] as i32 + j),
                        255,
                    ],
                );
            }
        }
    }
    ore_tile(&mut buf, tile::COAL_ORE, [38, 38, 38], 121);
    ore_tile(&mut buf, tile::IRON_ORE, [180, 140, 100], 131);
    ore_tile(&mut buf, tile::DIAMOND_ORE, [110, 225, 225], 141);

    // -- Fase 5 (crafting): mesa de trabajo, antorcha, cofre y horno --

    // -- Crafting table top: tablones + rejilla de fabricación oscura --
    {
        planks_tile(&mut buf, tile::CRAFTING_TABLE_TOP, 151);
        let grid = [4u16, 9];
        for &g in &grid {
            for k in 0..TILE {
                set_px(&mut buf, tile::CRAFTING_TABLE_TOP, g, k, [96, 66, 36, 255]);
                set_px(&mut buf, tile::CRAFTING_TABLE_TOP, k, g, [96, 66, 36, 255]);
            }
        }
    }

    // -- Crafting table side: tablones + silueta de herramientas --
    {
        planks_tile(&mut buf, tile::CRAFTING_TABLE_SIDE, 161);
        // Sierra: diagonal oscura con dientes (zona superior izquierda).
        for k in 0..6u16 {
            set_px(&mut buf, tile::CRAFTING_TABLE_SIDE, 2 + k, 8 - k, [70, 70, 76, 255]);
            if k % 2 == 0 {
                set_px(&mut buf, tile::CRAFTING_TABLE_SIDE, 2 + k, 9 - k, [90, 90, 96, 255]);
            }
        }
        // Martillo: mango vertical + cabeza (zona inferior derecha).
        for k in 6..13u16 {
            set_px(&mut buf, tile::CRAFTING_TABLE_SIDE, 10, k, [110, 78, 44, 255]);
        }
        for x in 8..13u16 {
            set_px(&mut buf, tile::CRAFTING_TABLE_SIDE, x, 5, [80, 80, 86, 255]);
            set_px(&mut buf, tile::CRAFTING_TABLE_SIDE, x, 6, [60, 60, 66, 255]);
        }
    }

    // -- Torch (pedido del usuario, 17-dic-2026): SIN fondo (alfa 0) para
    //    que se vea como un palo con llama, no como un bloque. El tile
    //    tiene: palo de 2 px (columnas 7,8, filas 6..15) y llama en un
    //    bloque 4×4 completo (columnas 6..9, filas 2..5). La malla 3D
    //    (`meshing::torch_geometry`) mapea esas dos sub-regiones en dos
    //    cajas sólidas (palo fino + llama algo más ancha). El icono/hotbar
    //    usa el tile entero: silueta transparente de antorcha. --
    {
        // Fondo transparente explícito (el atlas nace en magenta para
        // detectar tiles sin cubrir).
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::TORCH, x, y, [0, 0, 0, 0]);
            }
        }
        // Palo de madera: 2 px de ancho, centro inferior (filas 6..15).
        for y in 6..=15u16 {
            let c = if y % 2 == 0 {
                [146, 106, 56, 255]
            } else {
                [118, 84, 44, 255]
            };
            set_px(&mut buf, tile::TORCH, 7, y, c);
            set_px(&mut buf, tile::TORCH, 8, y, c);
        }
        // Llama: bloque de 4×4 px COMPLETO (columnas 6..9, filas 2..5)
        // sin huecos interiores — es la UV de la caja de la llama.
        let flame_rows: [[[u8; 4]; 4]; 4] = [
            [
                [255, 140, 24, 255],
                [255, 214, 70, 255],
                [255, 214, 70, 255],
                [255, 140, 24, 255],
            ],
            [
                [255, 214, 70, 255],
                [255, 244, 150, 255],
                [255, 244, 150, 255],
                [255, 214, 70, 255],
            ],
            [
                [255, 140, 24, 255],
                [255, 214, 70, 255],
                [255, 214, 70, 255],
                [255, 140, 24, 255],
            ],
            [
                [230, 110, 20, 255],
                [255, 140, 24, 255],
                [255, 140, 24, 255],
                [230, 110, 20, 255],
            ],
        ];
        for (dy, row) in flame_rows.iter().enumerate() {
            for (dx, c) in row.iter().enumerate() {
                set_px(&mut buf, tile::TORCH, 6 + dx as u16, 2 + dy as u16, *c);
            }
        }
    }

    // -- Chest front: tablones + banda oscura + cerradura --
    {
        planks_tile(&mut buf, tile::CHEST_FRONT, 181);
        // Junta de la tapa.
        for x in 0..TILE {
            set_px(&mut buf, tile::CHEST_FRONT, x, 5, [110, 78, 44, 255]);
        }
        // Cerradura: placa gris con ojo oscuro.
        for y in 4..8u16 {
            for x in 7..9u16 {
                set_px(&mut buf, tile::CHEST_FRONT, x, y, [158, 158, 164, 255]);
            }
        }
        set_px(&mut buf, tile::CHEST_FRONT, 7, 5, [50, 50, 54, 255]);
        set_px(&mut buf, tile::CHEST_FRONT, 8, 6, [50, 50, 54, 255]);
    }

    // -- Chest top: tablones + borde oscuro --
    {
        planks_tile(&mut buf, tile::CHEST_TOP, 191);
        for k in 0..TILE {
            set_px(&mut buf, tile::CHEST_TOP, k, 0, [110, 78, 44, 255]);
            set_px(&mut buf, tile::CHEST_TOP, k, TILE - 1, [110, 78, 44, 255]);
            set_px(&mut buf, tile::CHEST_TOP, 0, k, [110, 78, 44, 255]);
            set_px(&mut buf, tile::CHEST_TOP, TILE - 1, k, [110, 78, 44, 255]);
        }
    }

    // -- Furnace front: piedra + hueco oscuro de combustion --
    {
        noise_tile(&mut buf, tile::FURNACE_FRONT, [125, 125, 125], 11, 201);
        // Marco del hueco.
        for x in 3..13u16 {
            set_px(&mut buf, tile::FURNACE_FRONT, x, 7, [80, 80, 84, 255]);
            set_px(&mut buf, tile::FURNACE_FRONT, x, 14, [80, 80, 84, 255]);
        }
        for y in 7..15u16 {
            set_px(&mut buf, tile::FURNACE_FRONT, 3, y, [80, 80, 84, 255]);
            set_px(&mut buf, tile::FURNACE_FRONT, 12, y, [80, 80, 84, 255]);
        }
        // Hueco oscuro (horno apagado; la llama animada llega en Fase 7).
        for y in 8..14u16 {
            for x in 4..12u16 {
                set_px(&mut buf, tile::FURNACE_FRONT, x, y, [32, 32, 36, 255]);
            }
        }
        // Pisas de combustible en el fondo del hueco.
        for x in 5..11u16 {
            set_px(&mut buf, tile::FURNACE_FRONT, x, 13, [58, 44, 30, 255]);
        }
    }

    // -- Furnace top: piedra + cuadro oscuro central --
    {
        noise_tile(&mut buf, tile::FURNACE_TOP, [125, 125, 125], 11, 211);
        for y in 5..11u16 {
            for x in 5..11u16 {
                let border = x == 5 || x == 10 || y == 5 || y == 10;
                set_px(
                    &mut buf,
                    tile::FURNACE_TOP,
                    x,
                    y,
                    if border {
                        [80, 80, 84, 255]
                    } else {
                        [46, 46, 50, 255]
                    },
                );
            }
        }
    }

    // -- Fase 8 (day/night): Bed. Modelo simple del roadmap: una textura
    //    para todas las caras (vista cenital de la cama: almohada blanca +
    //    manta roja con pliegue y borde oscuro) --
    {
        noise_tile(&mut buf, tile::BED, [152, 34, 34], 8, 221);
        // Almohada: rectángulo blanco redondeado en la cabecera (arriba).
        for y in 1..5u16 {
            for x in 2..14u16 {
                set_px(&mut buf, tile::BED, x, y, [232, 232, 226, 255]);
            }
        }
        set_px(&mut buf, tile::BED, 2, 1, [200, 200, 194, 255]);
        set_px(&mut buf, tile::BED, 13, 1, [200, 200, 194, 255]);
        set_px(&mut buf, tile::BED, 2, 4, [200, 200, 194, 255]);
        set_px(&mut buf, tile::BED, 13, 4, [200, 200, 194, 255]);
        // Pliegue de la manta: línea rojo oscuro bajo la almohada.
        for x in 1..15u16 {
            set_px(&mut buf, tile::BED, x, 5, [104, 22, 22, 255]);
        }
        // Borde oscuro del marco.
        for k in 0..TILE {
            set_px(&mut buf, tile::BED, k, 0, [88, 18, 18, 255]);
            set_px(&mut buf, tile::BED, k, TILE - 1, [88, 18, 18, 255]);
            set_px(&mut buf, tile::BED, 0, k, [88, 18, 18, 255]);
            set_px(&mut buf, tile::BED, TILE - 1, k, [88, 18, 18, 255]);
        }
    }

    // -- Fase 10 (mobs): Wool. Recreación original de lana blanca: base
    //    muy clara con ruido suave + "bultos" de lana (píxeles más claros
    //    y sombras grises dispersas), sin copiar la textura del juego. --
    {
        noise_tile(&mut buf, tile::WOOL, [236, 236, 232], 10, 311);
        let mut rng = Rng::new(312);
        // Mechones: pares de píxeles brillantes con sombra debajo.
        for _ in 0..14 {
            let x = rng.range(1, TILE as i32 - 2) as u16;
            let y = rng.range(1, TILE as i32 - 2) as u16;
            set_px(&mut buf, tile::WOOL, x, y, [252, 252, 250, 255]);
            set_px(&mut buf, tile::WOOL, x + 1, y, [246, 246, 242, 255]);
            if y + 1 < TILE {
                set_px(&mut buf, tile::WOOL, x, y + 1, [214, 214, 210, 255]);
            }
        }
        // Bordes suavizados (lana "esponjosa"): esquinas ligeramente gris.
        for &(x, y) in &[(0, 0), (15, 0), (0, 15), (15, 15)] {
            set_px(&mut buf, tile::WOOL, x, y, [206, 206, 202, 255]);
        }
    }

    // -- Fase 22B (ROADMAP 22B §2; wiki Wool_2011 data 1-15): las 15
    //    lanas de colores — el MISMO patrón de ruido que la lana
    //    blanca teñido por el color de su tinte (los RGB son los de
    //    los iconos de tinte de 22A: tinta→negra, rosa→roja, cactus→
    //    verde, cacao→marrón, lapis→azul, hueso meal→blanca no-op).
    //    Recreación pixel-art ORIGINAL. --
    {
        let wools: [(usize, [u8; 3]); 15] = [
            (tile::ORANGE_WOOL, [224, 128, 32]),
            (tile::MAGENTA_WOOL, [192, 64, 176]),
            (tile::LIGHT_BLUE_WOOL, [96, 144, 224]),
            (tile::YELLOW_WOOL, [232, 200, 48]),
            (tile::LIME_WOOL, [136, 208, 48]),
            (tile::PINK_WOOL, [224, 136, 168]),
            (tile::GRAY_WOOL, [96, 96, 96]),
            (tile::LIGHT_GRAY_WOOL, [176, 176, 176]),
            (tile::CYAN_WOOL, [40, 168, 176]),
            (tile::PURPLE_WOOL, [136, 56, 168]),
            (tile::BLUE_WOOL, [38, 74, 168]),
            (tile::BROWN_WOOL, [124, 80, 44]),
            (tile::GREEN_WOOL, [64, 168, 64]),
            (tile::RED_WOOL, [196, 40, 40]),
            (tile::BLACK_WOOL, [34, 34, 42]),
        ];
        for (i, &(t, base)) in wools.iter().enumerate() {
            wool_tile(&mut buf, t, base, 5301 + i as u64);
        }
    }

    // -- Fase 11 (flujos): agua, lava y obsidiana. Los tiles de fluido se
    //    generan con `fluid_tile_pixels` (frame 0; la animación en ejecución
    //    actualiza los tiles de flujo con `update_part`). --
    blit_fluid_tile(&mut buf, tile::WATER_FLOW, 0);
    blit_fluid_tile(&mut buf, tile::WATER_STILL, 0);
    blit_fluid_tile(&mut buf, tile::LAVA_FLOW, 0);
    blit_fluid_tile(&mut buf, tile::LAVA_STILL, 0);

    // -- Obsidiana (wiki Obsidian: "deep purple and black"): base casi
    //    negra con vetas moradas y brillos violeta --
    {
        noise_tile(&mut buf, tile::OBSIDIAN, [20, 13, 32], 5, 911);
        let mut rng = Rng::new(912);
        for _ in 0..12 {
            let x = rng.range(1, TILE as i32 - 2) as u16;
            let y = rng.range(1, TILE as i32 - 2) as u16;
            set_px(&mut buf, tile::OBSIDIAN, x, y, [74, 54, 112, 255]);
            if y + 1 < TILE {
                set_px(&mut buf, tile::OBSIDIAN, x, y + 1, [46, 32, 74, 255]);
            }
        }
        for &(x, y) in &[(3, 12), (11, 4), (13, 13), (6, 7)] {
            set_px(&mut buf, tile::OBSIDIAN, x, y, [110, 86, 158, 255]);
        }
    }

    // -- Fase 12 (redstone): mineral, cable, antorcha, palanca, botón,
    //    placas, puerta y repetidor. Recreaciones ORIGINALES en la
    //    estética pixel-art de 16x16 (mismos colores aproximados que las
    //    texturas de 1.0, patrones propios). --

    // Mineral de redstone (wiki Redstone Ore): piedra + vetas rojas.
    ore_tile(&mut buf, tile::REDSTONE_ORE, [178, 44, 38], 161);
    // Mineral BRILLANTE: las vetas se encienden (luz 9 al pisarlo/clicarlo).
    ore_tile(&mut buf, tile::GLOWING_REDSTONE_ORE, [255, 96, 72], 171);
    {
        let mut rng = Rng::new(172);
        for _ in 0..6 {
            let x = rng.range(1, TILE as i32 - 1) as u16;
            let y = rng.range(1, TILE as i32 - 1) as u16;
            set_px(&mut buf, tile::GLOWING_REDSTONE_ORE, x, y, [255, 200, 160, 255]);
        }
    }

    // Cable de redstone (wiki Redstone Wire): el tile es UNIFORME (la
    // geometría lo corta en brazos finos — ver meshing). Oscuro sin
    // alimentación, rojo vivo con ella; el brillo por nivel lo aplica la
    // malla con el color del vértice ("glows dimmer the farther it is from
    // its source of power").
    noise_tile(&mut buf, tile::WIRE_OFF, [96, 18, 14], 8, 181);
    noise_tile(&mut buf, tile::WIRE_ON, [235, 30, 22], 10, 191);
    {
        let mut rng = Rng::new(192);
        for _ in 0..5 {
            let x = rng.range(0, TILE as i32) as u16;
            let y = rng.range(0, TILE as i32) as u16;
            set_px(&mut buf, tile::WIRE_ON, x, y, [255, 130, 100, 255]);
        }
    }

    // Antorcha de redstone APAGADA (wiki: "notably fainter than a coal
    // torch") / ENCENDIDA (llama roja, luz 7): SIN fondo (alfa 0) y misma
    // geometría de palo fino que la antorcha normal (antes eran cubos
    // opacos con fondo oscuro).
    for torch in [tile::RS_TORCH_OFF, tile::RS_TORCH_ON] {
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, torch, x, y, [0, 0, 0, 0]);
            }
        }
        // Palo: 2 px de ancho, centro inferior (filas 6..15).
        for y in 6..=15u16 {
            let c = if y % 2 == 0 {
                [146, 106, 56, 255]
            } else {
                [118, 84, 44, 255]
            };
            set_px(&mut buf, torch, 7, y, c);
            set_px(&mut buf, torch, 8, y, c);
        }
    }
    {
        // Bud apagado: bloque 4×4 rojo oscuro mate (misma sub-región que
        // la llama de la antorcha normal: columnas 6..9, filas 2..5).
        for y in 2..=5u16 {
            for x in 6..=9u16 {
                set_px(&mut buf, tile::RS_TORCH_OFF, x, y, [128, 26, 22, 255]);
            }
        }
        // Llama encendida: bloque 4×4 rojo con núcleo rosado.
        let rows: [[[u8; 4]; 4]; 4] = [
            [
                [200, 40, 30, 255],
                [255, 72, 58, 255],
                [255, 72, 58, 255],
                [200, 40, 30, 255],
            ],
            [
                [255, 72, 58, 255],
                [255, 170, 150, 255],
                [255, 170, 150, 255],
                [255, 72, 58, 255],
            ],
            [
                [200, 40, 30, 255],
                [255, 72, 58, 255],
                [255, 72, 58, 255],
                [200, 40, 30, 255],
            ],
            [
                [170, 35, 28, 255],
                [200, 40, 30, 255],
                [200, 40, 30, 255],
                [170, 35, 28, 255],
            ],
        ];
        for (dy, row) in rows.iter().enumerate() {
            for (dx, c) in row.iter().enumerate() {
                set_px(&mut buf, tile::RS_TORCH_ON, 6 + dx as u16, 2 + dy as u16, *c);
            }
        }
    }

    // Palanca (wiki Lever): base de piedra + mango con perilla. La
    // perilla GRIS indica OFF, la ROJA ON ("a visual change as the shaft
    // of the device moves from one side to the other").
    for (idx, knob) in [(tile::LEVER_OFF, [150, 150, 150, 255]), (tile::LEVER_ON, [235, 60, 50, 255])] {
        noise_tile(&mut buf, idx, [56, 46, 40], 6, 211);
        // Base de piedra ( adoquín) en la mitad inferior.
        for y in 10..15u16 {
            for x in 5..11u16 {
                let edge = x == 5 || x == 10 || y == 10 || y == 14;
                set_px(&mut buf, idx, x, y, if edge { [86, 86, 86, 255] } else { [122, 122, 122, 255] });
            }
        }
        // Mango: diagonal según el estado (arriba-izq OFF, arriba-der ON).
        let dir: i32 = if idx == tile::LEVER_OFF { -1 } else { 1 };
        for k in 0..5i32 {
            let x = (if dir < 0 { 7 - k } else { 8 + k }) as u16;
            let y = (10 - k) as u16;
            set_px(&mut buf, idx, x, y, [146, 106, 56, 255]);
            set_px(&mut buf, idx, (x as i32 - dir) as u16, y, [118, 84, 44, 255]);
        }
        // Perilla en la punta del mango.
        let kx = if dir < 0 { 3 } else { 12 };
        set_px(&mut buf, idx, kx, 5, knob);
        set_px(&mut buf, idx, (kx as i32 - dir) as u16, 5, knob);
        set_px(&mut buf, idx, kx, 6, knob);
    }

    // Botón de piedra (wiki Button: "the same texture as a block of
    // Stone"): losa de piedra pulida con borde.
    noise_tile(&mut buf, tile::BUTTON, [125, 125, 125], 9, 221);
    {
        for x in 3..13u16 {
            set_px(&mut buf, tile::BUTTON, x, 4, [160, 160, 160, 255]);
            set_px(&mut buf, tile::BUTTON, x, 11, [70, 70, 70, 255]);
        }
        for y in 4..12u16 {
            set_px(&mut buf, tile::BUTTON, 3, y, [90, 90, 90, 255]);
            set_px(&mut buf, tile::BUTTON, 12, y, [90, 90, 90, 255]);
        }
    }

    // Placa de presión de MADERA (wiki Pressure Plates): tablones con veta.
    noise_tile(&mut buf, tile::PLATE_WOOD, [164, 132, 82], 10, 231);
    {
        for x in 0..TILE {
            set_px(&mut buf, tile::PLATE_WOOD, x, 3, [120, 92, 54, 255]);
            set_px(&mut buf, tile::PLATE_WOOD, x, 12, [120, 92, 54, 255]);
        }
    }
    // Placa de presión de PIEDRA: piedra lisa clara con borde.
    noise_tile(&mut buf, tile::PLATE_STONE, [168, 168, 168], 8, 241);
    {
        for x in 0..TILE {
            set_px(&mut buf, tile::PLATE_STONE, x, 0, [110, 110, 110, 255]);
            set_px(&mut buf, tile::PLATE_STONE, x, 15, [110, 110, 110, 255]);
        }
        for y in 0..TILE {
            set_px(&mut buf, tile::PLATE_STONE, 0, y, [110, 110, 110, 255]);
            set_px(&mut buf, tile::PLATE_STONE, 15, y, [110, 110, 110, 255]);
        }
    }

    // Puerta de madera (wiki Wooden Door): tablones con marco de panel.
    // Mitad INFERIOR y SUPERIOR (la puerta ocupa 2 celdas).
    for (idx, seed) in [(tile::DOOR_BOTTOM, 251u64), (tile::DOOR_TOP, 261)] {
        noise_tile(&mut buf, idx, [156, 122, 72], 9, seed);
        // Marco del panel (borde oscuro + interior claro).
        for x in 1..15u16 {
            set_px(&mut buf, idx, x, 1, [104, 78, 44, 255]);
            set_px(&mut buf, idx, x, 14, [104, 78, 44, 255]);
        }
        for y in 1..15u16 {
            set_px(&mut buf, idx, 1, y, [104, 78, 44, 255]);
            set_px(&mut buf, idx, 14, y, [104, 78, 44, 255]);
        }
        // Veta vertical de la madera.
        for y in 2..14u16 {
            set_px(&mut buf, idx, 5, y, [132, 100, 58, 255]);
            set_px(&mut buf, idx, 10, y, [132, 100, 58, 255]);
        }
    }
    {
        // La mitad superior lleva el panel con la manija (cuadrado oscuro).
        set_px(&mut buf, tile::DOOR_TOP, 11, 8, [70, 52, 30, 255]);
        set_px(&mut buf, tile::DOOR_TOP, 12, 8, [70, 52, 30, 255]);
        set_px(&mut buf, tile::DOOR_TOP, 11, 9, [70, 52, 30, 255]);
        set_px(&mut buf, tile::DOOR_TOP, 12, 9, [70, 52, 30, 255]);
    }

    // Repetidor de redstone (wiki Redstone Repeater): dos antorchas sobre
    // una línea; INACTIVO (rojo oscuro) y ACTIVO (rojo vivo).
    for (idx, lit) in [(tile::REPEATER_OFF, false), (tile::REPEATER_ON, true)] {
        noise_tile(&mut buf, idx, [70, 62, 56], 6, 271);
        // Línea de circuito (tabla inferior).
        for x in 2..14u16 {
            set_px(&mut buf, idx, x, 11, [140, 130, 120, 255]);
        }
        // Las dos torres: palo + bud.
        let bud = if lit { [255, 72, 58, 255] } else { [128, 26, 22, 255] };
        let core = if lit { [255, 170, 150, 255] } else { [160, 40, 34, 255] };
        for &tx in &[4u16, 10] {
            for y in 6..11u16 {
                set_px(&mut buf, idx, tx, y, [118, 84, 44, 255]);
            }
            set_px(&mut buf, idx, tx, 5, bud);
            set_px(&mut buf, idx, tx, 4, bud);
            set_px(&mut buf, idx, tx, 4, core);
        }
        if lit {
            set_px(&mut buf, idx, 7, 11, [255, 120, 90, 255]);
        }
    }

    // -- Fase 12B (raíles y vagonetas): mineral de oro y los tres raíles
    // (wiki Gold Ore/Rail/Powered Rail/Detector Rail). Estos tiles se usan
    // en el drop y el hotbar (mini-cubo); el raíl COLOCADO se mallsea con
    // geometría procedural (brazos + traviesas, ver meshing.rs). --
    ore_tile(&mut buf, tile::GOLD_ORE, [252, 222, 62], 241);
    for (idx, steel, steel_dark) in [
        (tile::RAIL, [198u8, 198, 208], [148u8, 148, 158]),
        (tile::POWERED_RAIL, [250, 226, 96], [206, 172, 44]),
        (tile::DETECTOR_RAIL, [198, 198, 208], [148, 148, 158]),
    ] {
        // Balasto (grava grisácea).
        noise_tile(&mut buf, idx, [96, 92, 88], 10, 281 + idx as u64);
        // Traviesas: tres bandas horizontales de madera.
        for band in [2u16, 7, 12] {
            for y in band..band + 3 {
                for x in 1..15u16 {
                    let c = if y == band {
                        [126, 96, 58, 255]
                    } else if y == band + 2 {
                        [84, 62, 38, 255]
                    } else {
                        [110, 84, 50, 255]
                    };
                    set_px(&mut buf, idx, x, y, c);
                }
            }
        }
        // Rieles de acero: dos líneas verticales (cara clara + oscuro).
        for &sx in &[4u16, 10] {
            for y in 0..16u16 {
                set_px(
                    &mut buf,
                    idx,
                    sx,
                    y,
                    [steel[0], steel[1], steel[2], 255],
                );
                set_px(
                    &mut buf,
                    idx,
                    sx + 1,
                    y,
                    [steel_dark[0], steel_dark[1], steel_dark[2], 255],
                );
            }
        }
        if idx == tile::DETECTOR_RAIL {
            // Placa central del detector (6x6 con esquinas cortadas).
            for y in 5..11u16 {
                for x in 5..11u16 {
                    let corner = (x == 5 || x == 10) && (y == 5 || y == 10);
                    if !corner {
                        let c = if x == 5 || y == 5 {
                            [186, 186, 194, 255]
                        } else {
                            [150, 150, 158, 255]
                        };
                        set_px(&mut buf, idx, x, y, c);
                    }
                }
            }
        }
    }

    // -- Fase 13A (fuego): frame 0 del tile animado (wiki Fire:
    //    "animated face on all four sides"); en ejecución los frames
    //    siguientes se suben con `update_fire_tile` (mismo mecanismo que
    //    los fluidos). --
    blit_fire_tile(&mut buf, tile::FIRE, 0);

    // -- Fase 13B (wiki Nether Portal): frame 0 del vórtice púrpura
    //    animado; en ejecución los frames siguientes se suben con
    //    `update_portal_tile`. --
    blit_portal_tile(&mut buf, tile::NETHER_PORTAL, 0);

    // -- Fase 13C (wiki The Nether): los tres bloques del Nether.
    //    Netherrack: roca rojo-oscura "rather fragile" (recreación
    //    original en la estética pixel-art 16x16). --
    noise_tile(&mut buf, tile::NETHERRACK, [110, 34, 26], 14, 61);
    speckle_dark(&mut buf, tile::NETHERRACK, 24, 20, 62);
    {
        // Motas rojas más vivas (la roca del Nether tiene vetas
        // rojizas; recreación original).
        let mut rng = Rng::new(63);
        let (ox, oy) = tile_origin(tile::NETHERRACK);
        for _ in 0..14 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            let i = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            buf[i] = clamp255(buf[i] as i32 + 34);
            buf[i + 1] = clamp255(buf[i + 1] as i32 + 8);
        }
    }

    //    Soul sand: marrón-gris "dirt-type" con manchas oscuras que
    //    evocan el "collage of creeper-like faces" de su trivia (la
    //    textura original es asset con copyright; esto es una
    //    recreación original en la misma estética). --
    noise_tile(&mut buf, tile::SOUL_SAND, [104, 88, 66], 12, 71);
    speckle_dark(&mut buf, tile::SOUL_SAND, 28, 26, 72);
    speckle_dark(&mut buf, tile::SOUL_SAND, 14, 12, 73);

    //    Glowstone: bloque dorado que "glows indefinitely" — amarillo
    //    intenso con motas brillantes y otras oscuras (recreo original;
    //    la luminancia 15 la aporta `light_emission`). --
    noise_tile(&mut buf, tile::GLOWSTONE, [206, 158, 54], 16, 81);
    speckle_dark(&mut buf, tile::GLOWSTONE, 30, 12, 82);
    {
        let mut rng = Rng::new(83);
        let (ox, oy) = tile_origin(tile::GLOWSTONE);
        for _ in 0..18 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            let i = (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
            buf[i] = clamp255(buf[i] as i32 + 40);
            buf[i + 1] = clamp255(buf[i + 1] as i32 + 46);
            buf[i + 2] = clamp255(buf[i + 2] as i32 + 20);
        }
    }

    // -- Fase 13D (wiki Nether Fortress / Nether Wart / Monster
    //    Spawner): los cuatro bloques nuevos. --

    //    Nether brick: ladrillos rojo-oscura en hilada con junta
    //    corrida ("complexes made mainly of Nether Bricks"; recreación
    //    original en la estética pixel-art 16x16). --
    noise_tile(&mut buf, tile::NETHER_BRICK, [122, 52, 46], 10, 91);
    {
        // Mortero: línea horizontal cada 4 px + juntas verticales
        // corridas (cada hilada desplazada media ladrillo).
        for y in 0..TILE {
            let row = y / 4;
            let joint_a = (7 + row * 4) % TILE;
            let joint_b = (15 + row * 4) % TILE;
            for x in 0..TILE {
                if y % 4 == 3 || x == joint_a || x == joint_b {
                    set_px(&mut buf, tile::NETHER_BRICK, x, y, [72, 30, 27, 255]);
                }
            }
        }
        // Brillos sutiles sobre los ladrillos.
        let mut rng = Rng::new(92);
        for _ in 0..10 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            if y % 4 != 3 {
                set_px(
                    &mut buf,
                    tile::NETHER_BRICK,
                    x,
                    y,
                    [148, 66, 58, 255],
                );
            }
        }
    }

    //    Valla de ladrillo: tablones verticales rojo-oscura (el tile
    //    se usa en el mini-cubo del hotbar; en el mundo la valla se
    //    mallsea con postes procedurales — ver meshing.rs). --
    noise_tile(&mut buf, tile::NETHER_BRICK_FENCE, [122, 52, 46], 8, 93);
    for y in 0..TILE {
        for x in 0..TILE {
            // Tres tablones verticales con ranuras oscuras.
            if x == 4 || x == 5 || x == 11 || x == 12 {
                set_px(&mut buf, tile::NETHER_BRICK_FENCE, x, y, [72, 30, 27, 255]);
            } else if x == 0 || x == 15 {
                set_px(&mut buf, tile::NETHER_BRICK_FENCE, x, y, [96, 40, 36, 255]);
            }
        }
    }

    //    Moco del Nether: planta rojo-oscura con vástagos y "warts"
    //    más claras sobre fondo transparente — se dibuja como cruz de
    //    dos planos (meshing.rs, igual que el fuego). Recreación
    //    original; la wiki describe la planta pero no su sprite
    //    exacto. --
    {
        // Fondo transparente explícito (el atlas nace magenta).
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::NETHER_WART, x, y, [0, 0, 0, 0]);
            }
        }
        // Tallos verticales oscuros.
        for &(sx, sy0, sy1) in &[(5u16, 9u16, 14u16), (8, 7, 14), (11, 9, 14)] {
            for y in sy0..=sy1 {
                set_px(&mut buf, tile::NETHER_WART, sx, y, [96, 34, 26, 255]);
            }
        }
        // Vástagos (bolitas) rojas con sombra y brillo.
        let blobs: [(i32, i32, i32); 4] = [(5, 7, 3), (9, 5, 3), (12, 8, 3), (7, 10, 2)];
        for &(bx, by, r) in &blobs {
            for y in 0..TILE as i32 {
                for x in 0..TILE as i32 {
                    let d2 = (x - bx) * (x - bx) + (y - by) * (y - by);
                    if d2 <= r * r {
                        let c = if d2 == 0 || (x - bx + (y - by)) <= -1 {
                            [196, 52, 44, 255] // cara iluminada
                        } else {
                            [140, 34, 30, 255] // sombra
                        };
                        set_px(&mut buf, tile::NETHER_WART, x as u16, y as u16, c);
                    }
                }
            }
        }
        // Puntos brillantes en las vástagas más grandes.
        for &(x, y) in &[(4, 6), (8, 4), (11, 7)] {
            set_px(&mut buf, tile::NETHER_WART, x as u16, y as u16, [228, 84, 66, 255]);
        }
    }

    //    Generador de mobs: celosía gris oscura transparente
    //    ("transparent dark grey lattice structure"; las llamas
    //    interiores y la miniatura giratoria se omiten — simplificación
    //    documentada). Barras en los bordes y en la cruz central; el
    //    resto transparente (alpha 0), como el vidrio. --
    for y in 0..TILE {
        for x in 0..TILE {
            // Transparente explícito (el atlas nace magenta).
            set_px(&mut buf, tile::MONSTER_SPAWNER, x, y, [0, 0, 0, 0]);
            let bar = x <= 1 || x >= TILE - 2 || y <= 1 || y >= TILE - 2 || x == 7 || x == 8 || y == 7 || y == 8;
            if bar {
                // Borde de la barra: tono más oscuro para el relieve.
                let edge = x == 0 || x == TILE as u16 - 1 || y == 0 || y == TILE as u16 - 1;
                let c = if edge { [58, 58, 64, 255] } else { [98, 98, 106, 255] };
                set_px(&mut buf, tile::MONSTER_SPAWNER, x, y, c);
            }
        }
    }

    // -- Fase 14A (wiki Stone Bricks / End Stone / Technical blocks §
    //    End Portal Frame + End Portal): los seis bloques nuevos. --

    //    Stone Brick: ladrillos GRIS en hilada con junta corrida (mismo
    //    patrón que el Nether Brick pero en gris — "made mostly of
    //    Stone Brick"; recreación original). --
    noise_tile(&mut buf, tile::STONE_BRICK, [122, 122, 122], 9, 121);
    {
        for y in 0..TILE {
            let row = y / 4;
            let joint_a = (7 + row * 4) % TILE;
            let joint_b = (15 + row * 4) % TILE;
            for x in 0..TILE {
                if y % 4 == 3 || x == joint_a || x == joint_b {
                    set_px(&mut buf, tile::STONE_BRICK, x, y, [76, 76, 76, 255]);
                }
            }
        }
        let mut rng = Rng::new(122);
        for _ in 0..10 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            if y % 4 != 3 {
                set_px(&mut buf, tile::STONE_BRICK, x, y, [148, 148, 148, 255]);
            }
        }
    }

    //    End Stone: "white block with a mottled texture" (la original es
    //    un cobblestone azul oscuro con los colores invertidos —
    //    recreación original en crema pálido moteado). --
    noise_tile(&mut buf, tile::END_STONE, [216, 210, 158], 14, 123);
    speckle_dark(&mut buf, tile::END_STONE, 26, 24, 124);
    {
        let mut rng = Rng::new(125);
        for _ in 0..12 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            set_px(&mut buf, tile::END_STONE, x, y, [242, 238, 198, 255]);
        }
    }

    //    End Portal Frame — SUPERIOR: End Stone con "decorative
    //    bluish-green top": rectángulo hueco verde-azulado con esquinas
    //    "redondeadas" (las 4 esquinas del anillo se omiten). --
    {
        noise_tile(&mut buf, tile::END_PORTAL_FRAME_TOP, [216, 210, 158], 14, 123);
        for y in 0..TILE {
            for x in 0..TILE {
                let in_ring_zone = x >= 2 && x <= 13 && y >= 2 && y <= 13;
                let ring = (x == 2 || x == 13 || y == 2 || y == 13) && in_ring_zone;
                let corner = (x == 2 || x == 13) && (y == 2 || y == 13);
                if ring && !corner {
                    set_px(&mut buf, tile::END_PORTAL_FRAME_TOP, x, y, [46, 110, 100, 255]);
                }
            }
        }
    }

    //    End Portal Frame — LATERAL: mismo End Stone; la wiki dice que
    //    los lados llevan "hollow rounded rectangles" del mismo color
    //    y que "the bottom half of the blocks share a texture" (con End
    //    Stone): el rectángulo hueco vive en la mitad SUPERIOR. --
    {
        noise_tile(&mut buf, tile::END_PORTAL_FRAME_SIDE, [216, 210, 158], 14, 123);
        for y in 0..8u16 {
            for x in 0..TILE {
                let ring = (y == 1 || y == 6 || x == 1 || x == 14) && x >= 1 && x <= 14;
                let corner = (x == 1 || x == 14) && (y == 1 || y == 6);
                if ring && !corner {
                    set_px(&mut buf, tile::END_PORTAL_FRAME_SIDE, x, y, [46, 110, 100, 255]);
                }
            }
        }
    }

    //    End Portal Frame CON OJO — SUPERIOR: el mismo anillo con el
    //    Eye of Ender insertado en el centro ("inserts them to the top
    //    of the blocks"): iris verde-azulado con pupila oscura. --
    {
        for y in 0..TILE {
            for x in 0..TILE {
                let in_ring_zone = x >= 2 && x <= 13 && y >= 2 && y <= 13;
                let ring = (x == 2 || x == 13 || y == 2 || y == 13) && in_ring_zone;
                let corner = (x == 2 || x == 13) && (y == 2 || y == 13);
                let mut c = [216, 210, 158, 255];
                // Moteado sutil del End Stone de base.
                let m = ((x * 7 + y * 13) % 5) as i32 - 2;
                c[0] = clamp255(c[0] as i32 + m);
                c[1] = clamp255(c[1] as i32 + m);
                c[2] = clamp255(c[2] as i32 + m);
                if ring && !corner {
                    c = [46, 110, 100, 255];
                }
                set_px(&mut buf, tile::END_PORTAL_FRAME_EYE_TOP, x, y, c);
            }
        }
        // El ojo: círculos concéntricos centrados en (7.5, 7.5).
        for y in 0..TILE as i32 {
            for x in 0..TILE as i32 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r2 = dx * dx + dy * dy;
                if r2 <= 12.0 {
                    let c = if r2 <= 3.0 {
                        [16, 44, 48, 255] // pupila oscura
                    } else if r2 <= 8.0 {
                        [64, 170, 150, 255] // iris verde-azulado
                    } else {
                        [150, 226, 205, 255] // borde claro
                    };
                    set_px(&mut buf, tile::END_PORTAL_FRAME_EYE_TOP, x as u16, y as u16, c);
                }
            }
        }
    }

    //    End Portal: "white-on-black two-dimensional star map" — negro
    //    profundo con estrellas blancas deterministas. --
    {
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::END_PORTAL, x, y, [8, 6, 16, 255]);
            }
        }
        let mut rng = Rng::new(126);
        for _ in 0..34 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            let b = rng.range(120, 235) as u8;
            set_px(&mut buf, tile::END_PORTAL, x, y, [b, b, clamp255(b as i32 + 30), 255]);
        }
        // Tres estrellas destacadas.
        for &(x, y) in &[(3, 4), (9, 7), (13, 12)] {
            set_px(&mut buf, tile::END_PORTAL, x, y, [255, 255, 255, 255]);
        }
    }

    //    Dragon Egg (Fase 14C; wiki Dragon Egg — trofeo negro con
    //    motas púrpuras, recreación procedural ORIGINAL): base muy
    //    oscura tono purple-negro + motas púrpuras + brillos. --
    {
        noise_tile(&mut buf, tile::DRAGON_EGG, [16, 10, 24], 7, 127);
        let mut rng = Rng::new(128);
        // Motas púrpuras (el "escaliness" oscuro con purpura del wiki:
        // "black and scaly with purple eyes" adaptado a bloque).
        for _ in 0..26 {
            let x = rng.range(0, TILE as i32 - 1) as u16;
            let y = rng.range(0, TILE as i32 - 1) as u16;
            let v = rng.range(70, 130) as u8;
            set_px(&mut buf, tile::DRAGON_EGG, x, y, [v, v / 2, clamp255(v as i32 + 60), 255]);
        }
        // Brillos púrpura claro (escamas brillantes).
        for _ in 0..8 {
            let x = rng.range(1, TILE as i32 - 2) as u16;
            let y = rng.range(1, TILE as i32 - 2) as u16;
            set_px(&mut buf, tile::DRAGON_EGG, x, y, [176, 116, 224, 255]);
        }
    }

    // --- Fase 15A (ROADMAP 15A §2): tiles 65-69 de la fila 18 ---

    //    Bookshelf SIDE (65): estantería con libros — marco de tablones
    //    arriba/abajo + lomos de libros de colores (wiki Bookshelf: el
    //    lado es "an edited version of the plank texture" con libros).
    //    Recreación procedural ORIGINAL. --
    {
        // Fondo de tablones (mismo tono que planks_tile).
        let mut rng = Rng::new(301);
        for y in 0..TILE {
            for x in 0..TILE {
                let v = rng.range(-6, 6);
                set_px(
                    &mut buf,
                    tile::BOOKSHELF_SIDE,
                    x,
                    y,
                    [
                        clamp255(178 + v),
                        clamp255(142 + v),
                        clamp255(92 + v / 2),
                        255,
                    ],
                );
            }
        }
        // hueco de los libros (filas 3..12: zona oscura interior).
        for y in 3..13 {
            for x in 1..15 {
                set_px(&mut buf, tile::BOOKSHELF_SIDE, x, y, [58, 42, 26, 255]);
            }
        }
        // Lomos de libros: dos filas (3..7 y 8..12) de lomos verticales
        // de 2px con colores variados y sombras.
        let spines: [[u8; 3]; 8] = [
            [154, 62, 52],
            [62, 92, 154],
            [74, 122, 62],
            [142, 110, 52],
            [110, 62, 130],
            [162, 84, 62],
            [62, 122, 130],
            [122, 62, 62],
        ];
        let mut rng = Rng::new(302);
        for row in [3usize, 8] {
            let mut x = 1u16;
            let mut i = 0;
            while x < 15 {
                let c = spines[(i + row) % spines.len()];
                let w = 2;
                let top: usize = if rng.f01() < 0.3 { 1 } else { 0 };
                for dy in top..(5 - top) {
                    for dx in 0..w {
                        if x + dx >= 15 {
                            break;
                        }
                        let shade = if dx == 0 { 24 } else { 0 };
                        set_px(
                            &mut buf,
                            tile::BOOKSHELF_SIDE,
                            x + dx,
                            row as u16 + dy as u16,
                            [
                                clamp255(c[0] as i32 + shade),
                                clamp255(c[1] as i32 + shade),
                                clamp255(c[2] as i32 + shade),
                                255,
                            ],
                        );
                    }
                }
                x += w;
                i += 1;
            }
        }
        // Bordes de tablón (filas 0-2 y 13-15) con juntas.
        for y in [0u16, 13] {
            for x in 0..TILE {
                set_px(&mut buf, tile::BOOKSHELF_SIDE, x, y, [128, 98, 58, 255]);
            }
        }
    }

    //    Sugar Cane (65): tallos verticales verde pálido con vetas más
    //    oscuras (wiki Sugar Cane — recreación procedural ORIGINAL). --
    {
        let mut rng = Rng::new(311);
        for y in 0..TILE {
            for x in 0..TILE {
                // Bandas verticales: el tallo ocupa la mayor parte del
                // tile con bordes más oscuros (cada celda del mundo es
                // un tallo completo).
                let edge = x < 2 || x >= 14;
                let vein = x % 4 == 1;
                let mut r = 148;
                let mut g = 198;
                let mut b = 128;
                if vein {
                    r -= 26;
                    g -= 34;
                    b -= 24;
                }
                if edge {
                    r -= 44;
                    g -= 56;
                    b -= 40;
                }
                let v = rng.range(-7, 7);
                set_px(
                    &mut buf,
                    tile::SUGAR_CANE,
                    x,
                    y,
                    [clamp255(r + v), clamp255(g + v), clamp255(b + v), 255],
                );
            }
        }
        // Nodos más claros (anillos del tallo).
        for y in [4u16, 11] {
            for x in 2..14 {
                set_px(&mut buf, tile::SUGAR_CANE, x, y, [178, 220, 158, 255]);
            }
        }
    }

    //    Enchantment Table (67): mesa oscura con libro abierto rojo y
    //    runas púrpuras (wiki Enchanting — la mesa tiene un libro; el
    //    clon usa un solo tile para las 6 caras, documentado).
    //    Recreación procedural ORIGINAL. --
    {
        noise_tile(&mut buf, tile::ENCHANTMENT_TABLE, [96, 72, 48], 9, 321);
        // Libro abierto en el centro: páginas blancas + lomo rojo.
        for y in 5..11 {
            for x in 3..13 {
                let c = if x == 7 || x == 8 {
                    [150, 44, 44, 255u8] // lomo/.costura central
                } else if (y + x) % 5 == 0 {
                    [206, 200, 182, 255] // líneas de texto
                } else {
                    [232, 226, 208, 255] // página
                };
                set_px(&mut buf, tile::ENCHANTMENT_TABLE, x, y, c);
            }
        }
        // Runas púrpuras sueltas (el "glow" de la mesa).
        let mut rng = Rng::new(322);
        for _ in 0..6 {
            let x = rng.range(0, TILE as i32) as u16;
            let y = rng.range(0, TILE as i32) as u16;
            if y < 4 || y >= 12 || x < 2 || x >= 14 {
                set_px(&mut buf, tile::ENCHANTMENT_TABLE, x, y, [168, 96, 220, 255]);
            }
        }
    }

    //    Lapis Lazuli Ore (68): mineral azul sobre piedra (helper
    //    ore_tile, mismo patrón que carbón/hierro/diamante). --
    ore_tile(&mut buf, tile::LAPIS_ORE, [38, 74, 168], 331);

    //    Lapis Lazuli Block (69): bloque azul profundo con motas
    //    claras (wiki Lapis Lazuli: decorativo; recreación ORIGINAL). --
    {
        noise_tile(&mut buf, tile::LAPIS_BLOCK, [30, 58, 142], 8, 341);
        let mut rng = Rng::new(342);
        for _ in 0..14 {
            let x = rng.range(0, TILE as i32) as u16;
            let y = rng.range(0, TILE as i32) as u16;
            let v = rng.range(20, 60) as u8;
            set_px(
                &mut buf,
                tile::LAPIS_BLOCK,
                x,
                y,
                [clamp255(v as i32 + 10), clamp255(v as i32 + 40), clamp255(v as i32 + 110), 255],
            );
        }
    }

    //    Brewing Stand (70, Fase 15B; wiki Brewing Stand): losa base
    //    marrón oscuro (filas 12-15, ancho completo) + 3 brazos
    //    verticales (x 2-3, 7-8, 12-13) con puntas de latón dorado.
    //    Fondo TRANSPARENTE (se mallsea como CRUZ X con alpha cutout,
    //    mismo mecanismo que Fuego/Nether Wart). Recreación pixel-art
    //    ORIGINAL del modelo vanilla (losa + brazos), sin assets con
    //    copyright. --
    {
        let wood = [106u8, 76u8, 46u8];
        let wood_dark = [82u8, 58u8, 34u8];
        let wood_light = [130u8, 96u8, 60u8];
        let brass = [198u8, 168u8, 62u8];
        let brass_dark = [150u8, 124u8, 40u8];
        // Fondo TRANSPARENTE en todo el tile (el buffer arranca en
        // magenta = sin pintar; el mallado aplica alpha cutout).
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::BREWING_STAND, x, y, [0, 0, 0, 0]);
            }
        }
        // Losa base (filas 12-15): borde superior claro, cuerpo con
        // ruido de madera.
        let mut rng = Rng::new(351);
        for y in 12..16u16 {
            for x in 0..TILE {
                let c = if y == 12 {
                    wood_light
                } else if (x + y) % 3 == 0 {
                    wood_dark
                } else {
                    wood
                };
                set_px(&mut buf, tile::BREWING_STAND, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // 3 brazos (x 2-3, 7-8, 12-13) desde la losa (fila 11) hasta
        // la fila 6; puntas de latón (filas 5-6).
        for arm_x in [2u16, 7, 12] {
            for y in 7..12u16 {
                for dx in 0..2 {
                    let c = if dx == 0 { wood_light } else { wood };
                    // Motas de ruido en el brazo.
                    if rng.range(0, 4) == 0 {
                        set_px(
                            &mut buf,
                            tile::BREWING_STAND,
                            arm_x + dx,
                            y,
                            [wood_dark[0], wood_dark[1], wood_dark[2], 255],
                        );
                    } else {
                        set_px(&mut buf, tile::BREWING_STAND, arm_x + dx, y, [c[0], c[1], c[2], 255]);
                    }
                }
            }
            // Punta de latón (copa del brazo).
            for y in 5..7u16 {
                for dx in 0..2 {
                    let c = if y == 5 { brass } else { brass_dark };
                    set_px(&mut buf, tile::BREWING_STAND, arm_x + dx, y, [c[0], c[1], c[2], 255]);
                }
            }
            // Borde lateral oscuro del brazo (profundidad).
            set_px(&mut buf, tile::BREWING_STAND, arm_x + 2, 7, [wood_dark[0], wood_dark[1], wood_dark[2], 255]);
        }
        // (Las filas 0-4 quedan con el fondo transparente ya pintado.)
    }

    // --- Fase 16C (wiki Mushroom/Huge_Mushroom/Melon 2011): tiles
    // 71-79. Recreaciones pixel-art ORIGINALES 16x16 (sin assets con
    // copyright), misma estética que el resto del atlas. --

    //    Brown Mushroom (71): planta con fondo TRANSPARENTE (se
    //    mallsea como CRUZ X): copa marrón ovalada + pálido. Wiki
    //    Mushroom_2011: data=39, "Brown Mushrooms produce light
    //    (level 1)". --
    {
        let cap = [136u8, 92u8, 52u8];
        let cap_dark = [102u8, 66u8, 36u8];
        let stem = [198u8, 180u8, 150u8];
        let stem_dark = [158u8, 140u8, 112u8];
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::MUSHROOM_BROWN, x, y, [0, 0, 0, 0]);
            }
        }
        // Copa (filas 6-9, x 4-11 con esquinas recortadas).
        for y in 6..10u16 {
            let inset = if y == 6 || y == 9 { 2 } else { 0 };
            for x in (4 + inset)..(12 - inset) {
                let c = if (x * 3 + y) % 5 == 0 { cap_dark } else { cap };
                set_px(&mut buf, tile::MUSHROOM_BROWN, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Pálido (filas 10-13, x 7-8).
        for y in 10..14u16 {
            for x in 7..9u16 {
                let c = if x == 7 { stem } else { stem_dark };
                set_px(&mut buf, tile::MUSHROOM_BROWN, x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }

    //    Red Mushroom (72): misma planta, copa ROJA con motas claras
    //    (wiki Mushroom trivia: se parece a la Amanita muscaria —
    //    recreación original). --
    {
        let cap = [178u8, 44u8, 40u8];
        let cap_dark = [140u8, 30u8, 28u8];
        let spot = [236u8, 226u8, 214u8];
        let stem = [210u8, 196u8, 168u8];
        let stem_dark = [168u8, 152u8, 124u8];
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::MUSHROOM_RED, x, y, [0, 0, 0, 0]);
            }
        }
        for y in 6..10u16 {
            let inset = if y == 6 || y == 9 { 2 } else { 0 };
            for x in (4 + inset)..(12 - inset) {
                let c = if (x * 3 + y) % 5 == 0 { cap_dark } else { cap };
                set_px(&mut buf, tile::MUSHROOM_RED, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Motas claras (Amanita).
        for &(sx, sy) in &[(5u16, 7u16), (8, 6), (10, 8)] {
            set_px(&mut buf, tile::MUSHROOM_RED, sx, sy, [spot[0], spot[1], spot[2], 255]);
        }
        for y in 10..14u16 {
            for x in 7..9u16 {
                let c = if x == 7 { stem } else { stem_dark };
                set_px(&mut buf, tile::MUSHROOM_RED, x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }

    //    Melon Block (73): rayas verticales verdes (estética del
    //    bloque vanilla, recreación original). Wiki Melon_2011:
    //    sólido, opaco, tool=sword. --
    {
        let light = [148u8, 196u8, 84u8];
        let dark = [96u8, 152u8, 52u8];
        let mut rng = Rng::new(360);
        for y in 0..TILE {
            for x in 0..TILE {
                // Rayas verticales: 2 de cada 5 columnas oscuras.
                let base = if x % 5 < 2 { dark } else { light };
                let n = rng.range(-6, 7);
                set_px(
                    &mut buf,
                    tile::MELON_BLOCK,
                    x,
                    y,
                    [clamp255(base[0] as i32 + n), clamp255(base[1] as i32 + n), clamp255(base[2] as i32 + n), 255],
                );
            }
        }
    }

    //    Melon Stem (74): planta con fondo TRANSPARENTE (CRUZ X):
    //    tallo verde corto + dos hojas. Wiki Melon_Seeds_2011: el
    //    tallo crece desde la semilla; las etapas comparten tile
    //    (simplificación documentada, como el Moco). --
    {
        let leaf = [120u8, 168u8, 60u8];
        let leaf_dark = [88u8, 132u8, 44u8];
        let stem_c = [96u8, 128u8, 48u8];
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::MELON_STEM, x, y, [0, 0, 0, 0]);
            }
        }
        // Tallo (filas 9-13, x 7-8).
        for y in 9..14u16 {
            for x in 7..9u16 {
                let c = if x == 7 { stem_c } else { leaf_dark };
                set_px(&mut buf, tile::MELON_STEM, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Hojas (bloques ovalados a ambos lados, filas 6-9).
        for &(lx, ly) in &[(3u16, 7u16), (4, 6), (4, 8), (10, 7), (11, 6), (11, 8)] {
            set_px(&mut buf, tile::MELON_STEM, lx, ly, [leaf[0], leaf[1], leaf[2], 255]);
        }
        for &(lx, ly) in &[(4u16, 7u16), (10, 6), (10, 8), (5, 8), (11, 7)] {
            set_px(&mut buf, tile::MELON_STEM, lx, ly, [leaf_dark[0], leaf_dark[1], leaf_dark[2], 255]);
        }
    }

    //    Copa marrón de hongo grande (75): textura moteada marrón
    //    (wiki Huge_Mushroom: la cara superior de la copa es la
    //    textura de champiñón marrón). --
    {
        noise_tile(&mut buf, tile::MUSHROOM_CAP_BROWN, [124, 80, 44], 10, 361);
        let mut rng = Rng::new(362);
        for _ in 0..10 {
            let x = rng.range(0, TILE as i32) as u16;
            let y = rng.range(0, TILE as i32) as u16;
            let dark = rng.range(0, 2) == 0;
            let c = if dark { [88, 56, 30, 255] } else { [156, 104, 60, 255] };
            set_px(&mut buf, tile::MUSHROOM_CAP_BROWN, x, y, c);
        }
    }

    //    Poros marrones (76): wiki Huge_Mushroom gallery — "The pores
    //    that are on the top and bottom of stalk blocks and on the
    //    bottom of cap blocks": fondo marrón con agujeros oscuros. --
    {
        noise_tile(&mut buf, tile::MUSHROOM_PORE_BROWN, [104, 66, 36], 8, 363);
        // Agujeros 2x2 en patrón disperso (determinista).
        let mut rng = Rng::new(364);
        for _ in 0..6 {
            let x = rng.range(1, TILE as i32 - 2) as u16;
            let y = rng.range(1, TILE as i32 - 2) as u16;
            for dy in 0..2u16 {
                for dx in 0..2u16 {
                    set_px(&mut buf, tile::MUSHROOM_PORE_BROWN, x + dx, y + dy, [52, 32, 16, 255]);
                }
            }
        }
    }

    //    Copa roja de hongo grande (77): rojo con motas claras. --
    {
        noise_tile(&mut buf, tile::MUSHROOM_CAP_RED, [172, 46, 42], 10, 365);
        let mut rng = Rng::new(366);
        for _ in 0..8 {
            let x = rng.range(0, TILE as i32) as u16;
            let y = rng.range(0, TILE as i32) as u16;
            set_px(&mut buf, tile::MUSHROOM_CAP_RED, x, y, [230, 218, 206, 255]);
        }
    }

    //    Poros rojizos (78): lados/abajo de la copa roja. --
    {
        noise_tile(&mut buf, tile::MUSHROOM_PORE_RED, [148, 58, 52], 8, 367);
        let mut rng = Rng::new(368);
        for _ in 0..6 {
            let x = rng.range(1, TILE as i32 - 2) as u16;
            let y = rng.range(1, TILE as i32 - 2) as u16;
            for dy in 0..2u16 {
                for dx in 0..2u16 {
                    set_px(&mut buf, tile::MUSHROOM_PORE_RED, x + dx, y + dy, [84, 30, 26, 255]);
                }
            }
        }
    }

    //    Stalk de hongo grande (79): fibra pálida vertical (wiki:
    //    "light=2 (stalk only)"; una sola textura en las 6 caras —
    //    simplificación documentada; la wiki dice poros arriba/abajo).
    //    --
    {
        let base = [168u8, 150u8, 118u8];
        let dark = [134u8, 118u8, 88u8];
        let light = [198u8, 180u8, 148u8];
        let mut rng = Rng::new(369);
        for y in 0..TILE {
            for x in 0..TILE {
                let c = match x % 4 {
                    0 => dark,
                    2 => light,
                    _ => base,
                };
                let n = rng.range(-5, 6);
                set_px(
                    &mut buf,
                    tile::MUSHROOM_STALK,
                    x,
                    y,
                    [clamp255(c[0] as i32 + n), clamp255(c[1] as i32 + n), clamp255(c[2] as i32 + n), 255],
                );
            }
        }
    }

    // -- Fase 16F: nieve (fila 20 del atlas) --
    //
    //    Capa de nieve (tile 80): blanco con motas azuladas pálidas
    //    (recreación pixel-art ORIGINAL — estética 16×16; la wiki
    //    Snow_2011 data=78 es un "block modifier" transparente).
    {
        let base = [244u8, 248u8, 252u8];
        let fleck = [216u8, 228u8, 244u8];
        let mut rng = Rng::new(416);
        for y in 0..TILE {
            for x in 0..TILE {
                let mote = rng.range(0, 12) == 0;
                let c = if mote { fleck } else { base };
                let n = rng.range(-3, 4);
                set_px(
                    &mut buf,
                    tile::SNOW_LAYER,
                    x,
                    y,
                    [clamp255(c[0] as i32 + n), clamp255(c[1] as i32 + n), clamp255(c[2] as i32 + n), 255],
                );
            }
        }
    }
    //    Bloque de nieve (tile 81): blanco más limpio con una rejilla
    //    sutil de compactación (líneas cada 4 px apenas más oscuras —
    //    recreación ORIGINAL; wiki Snow_Block_2011 data=80).
    {
        let base = [250u8, 252u8, 255u8];
        let grid = [228u8, 236u8, 248u8];
        let mut rng = Rng::new(417);
        for y in 0..TILE {
            for x in 0..TILE {
                let line = x % 4 == 3 || y % 4 == 3;
                let c = if line { grid } else { base };
                let n = rng.range(-2, 3);
                set_px(
                    &mut buf,
                    tile::SNOW_BLOCK,
                    x,
                    y,
                    [clamp255(c[0] as i32 + n), clamp255(c[1] as i32 + n), clamp255(c[2] as i32 + n), 255],
                );
            }
        }
    }

    // -- Fase 17B: jukebox (fila 20 del atlas — llena 4×21=84) --
    //
    //    Lados (tile 83): madera oscura estilo Note Block (wiki
    //    Jukebox: «the Note Block's texture on all other sides»; el
    //    clon no tiene Note Block → recreación ORIGINAL en veta de
    //    madera oscura, distintiva de los tablones de roble claros).
    {
        let mut rng = Rng::new(418);
        for y in 0..TILE {
            let plank = y / 4; // 0..3
            let seam = y % 4 == 0;
            let base_shift = plank as i32 * 3 - 5;
            for x in 0..TILE {
                let mut r = 118 + base_shift + rng.range(-6, 6);
                let mut g = 82 + base_shift + rng.range(-6, 6);
                let mut b = 52 + base_shift / 2 + rng.range(-5, 5);
                if seam {
                    r -= 38;
                    g -= 28;
                    b -= 18;
                } else if rng.f01() < 0.06 {
                    r -= 24;
                    g -= 18;
                    b -= 12;
                }
                set_px(
                    &mut buf,
                    tile::JUKEBOX_SIDE,
                    x,
                    y,
                    [clamp255(r), clamp255(g), clamp255(b), 255],
                );
            }
        }
    }
    //    Tapa superior (tile 82): la misma madera oscura con un círculo
    //    central oscuro (el «agujero del disco» — recreación ORIGINAL
    //    pixel-art 16×16; wiki Jukebox usa una tapa propia distinta de
    //    los lados).
    {
        let mut rng = Rng::new(419);
        let cx = 7.5f32;
        let cy = 7.5f32;
        for y in 0..TILE {
            let plank = y / 4;
            let seam = y % 4 == 0;
            let base_shift = plank as i32 * 3 - 5;
            for x in 0..TILE {
                let mut r = 118 + base_shift + rng.range(-6, 6);
                let mut g = 82 + base_shift + rng.range(-6, 6);
                let mut b = 52 + base_shift / 2 + rng.range(-5, 5);
                if seam {
                    r -= 38;
                    g -= 28;
                    b -= 18;
                }
                // Círculo oscuro central (el disco / el eje).
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d2 = dx * dx + dy * dy;
                if d2 <= 20.0 {
                    // Vinilo negro azabache.
                    r = 34;
                    g = 27;
                    b = 25;
                    if d2 <= 5.0 {
                        // Eje central más oscuro.
                        r = 18;
                        g = 14;
                        b = 13;
                    } else if dx < -1.0 && dy < -1.0 {
                        // Brillo sutil arriba-izq (bisel del vinilo).
                        r += 26;
                        g += 20;
                        b += 18;
                    }
                } else if d2 <= 26.0 {
                    // Anillo del borde del agujero.
                    r -= 30;
                    g -= 22;
                    b -= 14;
                }
                set_px(
                    &mut buf,
                    tile::JUKEBOX_TOP,
                    x,
                    y,
                    [clamp255(r), clamp255(g), clamp255(b), 255],
                );
            }
        }
    }

    // --- Fase 18A (agricultura; ROADMAP 18A §2): hierva alta, farmland
    // seca/húmeda y las 8 etapas del trigo. Recreaciones pixel-art
    // ORIGINALES (sin assets de Mojang), mismo criterio que las setas
    // de 16C: plantas con fondo transparente (mallado CRUZ X). --

    //    Hierva alta (tile 84; wiki Grass_Block_2011: «the tall grass
    //    that drops seeds when destroyed»): hojas verdes verticales
    //    con jitter sobre fondo transparente. --
    {
        let mut rng = Rng::new(5101);
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::TALL_GRASS, x, y, [0, 0, 0, 0]);
            }
        }
        // 5 hojas: x base 2,5,8,11,13 con alturas 6..12 y vaivén.
        for &(bx, h) in &[(2u16, 9u16), (5, 12), (8, 7), (11, 11), (13, 8)] {
            for k in 0..h {
                let y = TILE - 1 - k;
                // Vaivén sutil: la hoja se inclina ±1 px según k.
                let lean = if k > h / 2 { 1 } else { 0 };
                let x = bx + if rng.f01() < 0.3 { lean } else { 0 };
                if x >= TILE {
                    continue;
                }
                let shade = 96 + rng.range(0, 44) + (k as i32 / 3) * 6;
                let c = [
                    clamp255(shade / 2),
                    clamp255(shade + 40),
                    clamp255(shade / 4),
                    255,
                ];
                set_px(&mut buf, tile::TALL_GRASS, x, y, c);
            }
        }
    }

    //    Farmland SECA (tile 85; wiki Farmland_2011: «the top of the
    //    dirt's appearance changes, becoming ridged and bumpy like
    //    tilled soil»): tierra con surcos horizontales oscuros. --
    {
        let mut rng = Rng::new(5102);
        for y in 0..TILE {
            for x in 0..TILE {
                // Tierra base con ruido (paleta DIRT del atlas).
                let mut r = 121 + rng.range(-9, 9);
                let mut g = 85 + rng.range(-8, 8);
                let mut b = 58 + rng.range(-6, 6);
                // Surcos: filas 2,5,8,11,14 más oscuras (arado).
                if y % 3 == 2 {
                    r -= 34;
                    g -= 26;
                    b -= 18;
                } else if y % 3 == 0 {
                    r += 12;
                    g += 9;
                    b += 6;
                }
                set_px(
                    &mut buf,
                    tile::FARMLAND_DRY_TOP,
                    x,
                    y,
                    [clamp255(r), clamp255(g), clamp255(b), 255],
                );
            }
        }
    }

    //    Farmland HÚMEDA (tile 86; wiki Farmland_2011: «becomes darker
    //    to replicate the appearance of wet soil»): mismos surcos,
    //    paleta oscurecida (~35%). --
    {
        let mut rng = Rng::new(5103);
        for y in 0..TILE {
            for x in 0..TILE {
                let mut r = 82 + rng.range(-7, 7);
                let mut g = 56 + rng.range(-6, 6);
                let mut b = 38 + rng.range(-5, 5);
                if y % 3 == 2 {
                    r -= 24;
                    g -= 18;
                    b -= 12;
                } else if y % 3 == 0 {
                    r += 9;
                    g += 7;
                    b += 5;
                }
                set_px(
                    &mut buf,
                    tile::FARMLAND_WET_TOP,
                    x,
                    y,
                    [clamp255(r), clamp255(g), clamp255(b), 255],
                );
            }
        }
    }

    //    Cultivo de trigo, etapas 0..7 (tiles 87..94; wiki
    //    Wheat_2011/Wheat_Seeds_2011: «The image below shows the stages
    //    of growth from newly planted seeds to wheat that is ready for
    //    harvesting»). Procedural: tallos verdes que crecen en altura
    //    y maduran a dorado; etapa 7 con espigas. Recreación ORIGINAL. --
    {
        // Paleta: brote verde → maduro dorado (interpolación por etapa).
        let green = [96i32, 152, 52];
        let gold = [212, 176, 74];
        for stage in 0..8u16 {
            let idx = tile::WHEAT_0 + stage as usize;
            let mut rng = Rng::new(5110 + stage as u64);
            for y in 0..TILE {
                for x in 0..TILE {
                    set_px(&mut buf, idx, x, y, [0, 0, 0, 0]);
                }
            }
            // Altura de tallo: etapa 0 → 3 px; etapa 7 → 14 px.
            let h = 3 + stage as i32 * 11 / 7;
            // Número de tallos: 2 (etapa 0) → 7 (etapa 7).
            let n_stems = 2 + stage as i32 / 2;
            for s in 0..n_stems {
                // x repartido con jitter determinista (todo i32).
                let bx = 2i32 + s * 12 / n_stems.max(1) + rng.range(0, 2);
                if bx >= (TILE - 1) as i32 {
                    continue;
                }
                let mut lean = 0i32;
                for k in 0..h {
                    let y = TILE - 1 - k as u16;
                    // Interpolación verde→dorado según la etapa.
                    let t = stage as f32 / 7.0;
                    let r = clamp255((green[0] as f32 + (gold[0] as f32 - green[0] as f32) * t
                        + rng.range(-8, 8) as f32) as i32);
                    let g = clamp255((green[1] as f32 + (gold[1] as f32 - green[1] as f32) * t
                        + rng.range(-8, 8) as f32) as i32);
                    let b = clamp255((green[2] as f32 + (gold[2] as f32 - green[2] as f32) * t
                        + rng.range(-6, 6) as f32) as i32);
                    // Vaivén: los tallos altos se inclinan ±1 px arriba.
                    if k > h / 2 {
                        lean = if rng.f01() < 0.4 { 1 } else { 0 };
                    }
                    let x = (bx + lean).clamp(0, TILE as i32 - 1) as u16;
                    set_px(&mut buf, idx, x, y, [r, g, b, 255]);
                }
                // Espigas doradas en la punta de las etapas maduras.
                if stage >= 5 {
                    let y = TILE - 1 - h as u16;
                    let x = (bx + lean).clamp(0, TILE as i32 - 1) as u16;
                    set_px(&mut buf, idx, x, y, [240, 208, 96, 255]);
                    if stage >= 6 && x + 1 < TILE {
                        set_px(&mut buf, idx, x + 1, y, [188, 158, 28, 255]);
                    }
                }
            }
        }
    }

    // --- Fase 18B (leche y pastel; ROADMAP 18B §2): tiles del pastel.
    // Wiki Cake_2011: «appearing as a brown base topped with white
    // frosting and red sprinkles». Recreaciones pixel-art ORIGINALES
    // (sin assets de Mojang), mismo criterio que la agricultura 18A. --

    //    Topo (tile 95): glaseado blanco con virutas rojas
    //    deterministas. --
    {
        let mut rng = Rng::new(5120);
        for y in 0..TILE {
            for x in 0..TILE {
                let n = rng.range(-7, 8);
                set_px(
                    &mut buf,
                    tile::CAKE_TOP,
                    x,
                    y,
                    [
                        clamp255(238 + n),
                        clamp255(233 + n),
                        clamp255(226 + n),
                        255,
                    ],
                );
            }
        }
        // 12 virutas rojas repartidas (rejilla + jitter determinista).
        for k in 0..12u16 {
            let x = (1 + (k as i32 * 13 / 10) + rng.range(0, 2))
                .clamp(0, TILE as i32 - 2) as u16;
            let y = (1 + (k as i32 * 9 / 10) + rng.range(0, 2))
                .clamp(0, TILE as i32 - 2) as u16;
            set_px(&mut buf, tile::CAKE_TOP, x, y, [198, 42, 30, 255]);
            if k % 3 == 0 && x + 1 < TILE {
                set_px(&mut buf, tile::CAKE_TOP, x + 1, y, [234, 92, 66, 255]);
            }
        }
    }

    //    Lateral (tile 96): base marrón (esponja) con corona de
    //    glaseado blanca arriba (borde inferior ondulado ±1 px) y 3
    //    virutas rojas en el glaseado. --
    {
        let mut rng = Rng::new(5121);
        for y in 0..TILE {
            for x in 0..TILE {
                // Borde ondulado del glaseado: filas 0-2 sólidas; la
                // fila 3 gotea según x (2 de cada 3 columnas llevan
                // glaseado; la resto deja ver la esponja).
                let frosting = y < 3 || (y == 3 && x % 3 != 2);
                let c = if frosting {
                    let n = rng.range(-6, 7);
                    [
                        clamp255(240 + n),
                        clamp255(235 + n),
                        clamp255(228 + n),
                        255,
                    ]
                } else {
                    // Esponja marrón con ruido sutil.
                    let n = rng.range(-10, 11);
                    [
                        clamp255(178 + n),
                        clamp255(126 + n),
                        clamp255(82 + n),
                        255,
                    ]
                };
                set_px(&mut buf, tile::CAKE_SIDE, x, y, c);
            }
        }
        // Virutas rojas sobre el glaseado (filas 1-2).
        for &(vx, vy) in &[(3u16, 1u16), (8, 2), (12, 1)] {
            set_px(&mut buf, tile::CAKE_SIDE, vx, vy, [198, 42, 30, 255]);
        }
    }

    // --- Fase 19 (decoración; ROADMAP 19 §2): tiles de flores y
    // calabaza. Wiki Flower_2011 (rosa data 38 / diente de León 37) y
    // Pumpkin_2011 («Pumpkins can currently only be found with a
    // carved face»). Recreaciones pixel-art ORIGINALES (sin assets de
    // Mojang), mismo criterio que la agricultura 18A y el pastel 18B. --

    // Mascarilla de la cara tallada (ojos 2×2 + boca con dientes) —
    // la comparten la calabaza (agujeros OSCUROS: en 1.0 no emitía
    // luz) y el Jack-O-Lantern (agujeros BRILLANTES).
    fn face_mask(x: u16, y: u16) -> bool {
        // Ojos: 2×2 sólidos en (3..4, 4..5) y (11..12, 4..5).
        if (y == 4 || y == 5) && ((x >= 3 && x <= 4) || (x >= 11 && x <= 12)) {
            return true;
        }
        // Boca: sonrisa ancha fila 9 + fila 10 con 2 dientes (huecos).
        if y == 9 && x >= 3 && x <= 12 {
            return true;
        }
        if y == 10 && x >= 4 && x <= 11 && x != 6 && x != 9 {
            return true;
        }
        false
    }

    //    Rosa (tile 97): flor roja con tallo y hojas — fondo
    //    transparente (CRUZ X con alpha cutout, como TALL_GRASS). --
    {
        let mut rng = Rng::new(5130);
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::ROSE, x, y, [0, 0, 0, 0]);
            }
        }
        // Tallo: x=7..8 con vaivén, y=9..15; hojitas laterales.
        for y in 9..TILE {
            let x = 7 + if rng.f01() < 0.25 { 1 } else { 0 };
            set_px(&mut buf, tile::ROSE, x, y, [58, 122, 32, 255]);
            if y % 4 == 1 {
                set_px(
                    &mut buf,
                    tile::ROSE,
                    if x == 7 { 6 } else { 9 },
                    y,
                    [76, 148, 44, 255],
                );
            }
        }
        // Cabeza: pétalos rojos (elipse radio ~3 en (7,5)), borde
        // más oscuro y centro amarillo-verdoso.
        for y in 2..9i32 {
            for x in 3..12i32 {
                let dx = x - 7;
                let dy = y - 5;
                let d2 = dx * dx + dy * dy;
                if d2 <= 10 {
                    let edge = d2 >= 8;
                    let n = rng.range(-8, 9);
                    let c = if edge {
                        [clamp255(148 + n), clamp255(24 + n), clamp255(24 + n), 255]
                    } else {
                        [clamp255(204 + n), clamp255(42 + n), clamp255(38 + n), 255]
                    };
                    set_px(&mut buf, tile::ROSE, x as u16, y as u16, c);
                }
            }
        }
        set_px(&mut buf, tile::ROSE, 7, 5, [232, 196, 64, 255]);
        set_px(&mut buf, tile::ROSE, 8, 5, [212, 168, 48, 255]);
    }

    //    Diente de León (tile 98): misma silueta que la rosa pero
    //    pétalos AMARILLOS y cabeza algo más pequeña (la wiki 2011
    //    las distingue solo por color/forma). --
    {
        let mut rng = Rng::new(5131);
        for y in 0..TILE {
            for x in 0..TILE {
                set_px(&mut buf, tile::DANDELION, x, y, [0, 0, 0, 0]);
            }
        }
        for y in 9..TILE {
            let x = 7 + if rng.f01() < 0.25 { 1 } else { 0 };
            set_px(&mut buf, tile::DANDELION, x, y, [58, 122, 32, 255]);
            if y % 4 == 2 {
                set_px(
                    &mut buf,
                    tile::DANDELION,
                    if x == 7 { 6 } else { 9 },
                    y,
                    [76, 148, 44, 255],
                );
            }
        }
        for y in 3..9i32 {
            for x in 4..11i32 {
                let dx = x - 7;
                let dy = y - 5;
                let d2 = dx * dx + dy * dy;
                if d2 <= 7 {
                    let edge = d2 >= 5;
                    let n = rng.range(-8, 9);
                    let c = if edge {
                        [clamp255(196 + n), clamp255(158 + n), clamp255(24 + n), 255]
                    } else {
                        [clamp255(238 + n), clamp255(206 + n), clamp255(40 + n), 255]
                    };
                    set_px(&mut buf, tile::DANDELION, x as u16, y as u16, c);
                }
            }
        }
        set_px(&mut buf, tile::DANDELION, 7, 5, [172, 128, 18, 255]);
    }

    //    Topo de calabaza (tile 99): naranja con costillas radiales
    //    sutiles + tallo verde-marrón central. --
    {
        let mut rng = Rng::new(5132);
        for y in 0..TILE {
            for x in 0..TILE {
                let ridge = if x % 4 == 0 { 16 } else { 0 };
                let n = rng.range(-6, 7);
                let c = [
                    clamp255(206 + n - ridge),
                    clamp255(118 + n - ridge / 2),
                    clamp255(30 + n),
                    255,
                ];
                set_px(&mut buf, tile::PUMPKIN_TOP, x, y, c);
            }
        }
        // Tallo: 3×3 central con brillo.
        for y in 6..9u16 {
            for x in 6..9u16 {
                let c = if (x + y) % 2 == 0 {
                    [96, 108, 44, 255]
                } else {
                    [74, 88, 34, 255]
                };
                set_px(&mut buf, tile::PUMPKIN_TOP, x, y, c);
            }
        }
        set_px(&mut buf, tile::PUMPKIN_TOP, 7, 7, [120, 132, 58, 255]);
    }

    //    Lado de calabaza (tile 100): costillas verticales (surco
    //    oscuro cada 4 px) con ruido sutil. --
    {
        let mut rng = Rng::new(5133);
        for y in 0..TILE {
            for x in 0..TILE {
                let groove = x % 4 == 3;
                let n = rng.range(-6, 7);
                let c = if groove {
                    [clamp255(172 + n), clamp255(92 + n), clamp255(22 + n), 255]
                } else {
                    [clamp255(216 + n), clamp255(124 + n), clamp255(32 + n), 255]
                };
                set_px(&mut buf, tile::PUMPKIN_SIDE, x, y, c);
            }
        }
    }

    //    Cara de calabaza (tile 101): mismo lado + la mascarilla en
    //    AGUJEROS OSCUROS (calabaza 1.0 tallada pero SIN luz). --
    {
        let mut rng = Rng::new(5133);
        let hole = [52, 26, 6, 255];
        for y in 0..TILE {
            for x in 0..TILE {
                let groove = x % 4 == 3;
                let n = rng.range(-6, 7);
                let c = if face_mask(x, y) {
                    hole
                } else if groove {
                    [clamp255(172 + n), clamp255(92 + n), clamp255(22 + n), 255]
                } else {
                    [clamp255(216 + n), clamp255(124 + n), clamp255(32 + n), 255]
                };
                set_px(&mut buf, tile::PUMPKIN_FACE, x, y, c);
            }
        }
    }

    //    Cara del Jack-O-Lantern (tile 102): costillas ligeramente
    //    más cálidas + la misma mascarilla BRILLANTE (interior de
    //    la linterna — luz 15, §3.9). --
    {
        let mut rng = Rng::new(5134);
        let glow = [255, 214, 74, 255];
        let glow_edge = [250, 150, 30, 255];
        for y in 0..TILE {
            for x in 0..TILE {
                let groove = x % 4 == 3;
                let n = rng.range(-5, 6);
                let c = if face_mask(x, y) {
                    // Núcleo amarillo brillante; el borde de la
                    // mascarilla queda naranja encendido.
                    let edge = face_mask(x.saturating_sub(1), y)
                        || face_mask(x + 1, y)
                        || face_mask(x, y.saturating_sub(1))
                        || face_mask(x, y + 1);
                    if edge {
                        glow_edge
                    } else {
                        glow
                    }
                } else if groove {
                    [clamp255(186 + n), clamp255(102 + n), clamp255(24 + n), 255]
                } else {
                    [clamp255(228 + n), clamp255(134 + n), clamp255(34 + n), 255]
                };
                set_px(&mut buf, tile::JACK_O_LANTERN_FACE, x, y, c);
            }
        }
    }

    // -- Fase 20: Valla de madera (tile 103): listones VERTICALES
    //    con la misma paleta que los tablones de roble (juntas cada
    //    4 px oscurecidas + ruido). Se estira sobre las caras de las
    //    cajas del poste/brazos procedurales. --
    {
        let mut rng = Rng::new(5201);
        for y in 0..TILE {
            for x in 0..TILE {
                let plank = x / 4; // 0..3
                let seam = x % 4 == 0;
                let shift = plank as i32 * 4 - 6;
                let mut r = 184 + shift + rng.range(-6, 6);
                let mut g = 148 + shift + rng.range(-6, 6);
                let mut b = 95 + shift / 2 + rng.range(-6, 6);
                if seam {
                    r -= 45;
                    g -= 40;
                    b -= 30;
                } else if rng.f01() < 0.05 {
                    // junta horizontal aleatoria (extremo del listón)
                    r -= 30;
                    g -= 26;
                    b -= 20;
                }
                set_px(&mut buf, tile::FENCE, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }

    // -- Fase 20: Barras de hierro (tile 104): 4 barras VERTICALES
    //    de 3 px (brillo a la izquierda, sombra a la derecha) con
    //    huecos de 1 px TOTALMENTE TRANSPARENTES (alpha cutout — el
    //    pipeline ya funde alfa en las caras del cubo: el tile GLASS
    //    es semitransparente y se renderiza). --
    {
        let mut rng = Rng::new(5202);
        for y in 0..TILE {
            for x in 0..TILE {
                let slot = x % 4; // 0..3: 0-2 barra, 3 hueco
                if slot == 3 {
                    set_px(&mut buf, tile::IRON_BARS, x, y, [0, 0, 0, 0]);
                    continue;
                }
                let n = rng.range(-8, 8);
                let c = if slot == 0 {
                    [clamp255(222 + n), clamp255(222 + n), clamp255(228 + n), 255]
                } else if slot == 1 {
                    [clamp255(178 + n), clamp255(178 + n), clamp255(186 + n), 255]
                } else {
                    [clamp255(128 + n), clamp255(128 + n), clamp255(138 + n), 255]
                };
                set_px(&mut buf, tile::IRON_BARS, x, y, c);
            }
        }
    }

    // -- Fase 21A: Escalera de mano (tile 105): dos RIELES VERTICALES
    //    (x∈{2,3} y {12,13}) + TRAVESAÑOS horizontales cada 4 filas
    //    (y∈{1,2},{5,6},{9,10},{13,14}); el resto TOTALMENTE
    //    TRANSPARENTE (alpha cutout — precedente IRON_BARS 20: el
    //    pipeline ya funde alfa en las caras de las cajas). Paleta de
    //    tablones de roble (184/148/95) con ruido; Rng 5203 (patrón:
    //    valla 5201, barras 5202). --
    {
        let mut rng = Rng::new(5203);
        for y in 0..TILE {
            for x in 0..TILE {
                let rail = (x == 2 || x == 3) || (x == 12 || x == 13);
                let rung = y == 1 || y == 2 || y == 5 || y == 6 || y == 9 || y == 10
                    || y == 13 || y == 14;
                if !rail && !rung {
                    set_px(&mut buf, tile::LADDER, x, y, [0, 0, 0, 0]);
                    continue;
                }
                let shift = if rail { 0 } else { -8 }; // travesaño más oscuro.
                let n = rng.range(-6, 6);
                let mut r = 184 + shift + n;
                let mut g = 148 + shift + n;
                let mut b = 95 + shift / 2 + n;
                // Sombra en el borde derecho de cada riel (profundidad).
                if x == 3 || x == 13 {
                    r -= 30;
                    g -= 26;
                    b -= 20;
                }
                set_px(&mut buf, tile::LADDER, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }

    // -- Fase 21B: Trampilla (tile 106): panel de tablones de roble con
    //    MARCO (borde de 2 px más oscuro) y dos juntas horizontales —
    //    recreación original de la estética 16×16 (la textura 2011 era
    //    roble + marco). Paleta 184/148/95 con ruido; Rng 5204 (patrón:
    //    valla 5201, barras 5202, escalera 5203). --
    {
        let mut rng = Rng::new(5204);
        for y in 0..TILE {
            for x in 0..TILE {
                let n = rng.range(-6, 6);
                let mut r = 184 + n;
                let mut g = 148 + n;
                let mut b = 95 + n;
                // Marco: borde de 2 px (x/y en {0,1,14,15}).
                let frame = x < 2 || x > 13 || y < 2 || y > 13;
                // Juntas horizontales (filas 5 y 10) — tablones apilados.
                let seam = y == 5 || y == 10;
                if frame {
                    r -= 45;
                    g -= 38;
                    b -= 26;
                } else if seam {
                    r -= 25;
                    g -= 22;
                    b -= 16;
                }
                set_px(&mut buf, tile::TRAPDOOR, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }

    // -- Fase 21B: Portón de valla (tile 107): tablones de roble + DOS
    //    TRAVESAÑOS horizontales oscuros (y∈{3,4} y {11,12}) — el panel
    //    del portón 2011 llevaba dos travesaños. Rng 5205. --
    {
        let mut rng = Rng::new(5205);
        for y in 0..TILE {
            for x in 0..TILE {
                let n = rng.range(-6, 6);
                let mut r = 184 + n;
                let mut g = 148 + n;
                let mut b = 95 + n;
                // Travesaños (más oscuros, con sombra inferior).
                let rail = y == 3 || y == 4 || y == 11 || y == 12;
                if rail {
                    r -= 40;
                    g -= 34;
                    b -= 24;
                    if y == 4 || y == 12 {
                        r -= 15;
                        g -= 13;
                        b -= 10;
                    }
                }
                set_px(&mut buf, tile::FENCE_GATE, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }

    // -- Fase 22A: Cactus (tiles 108/109/110 — wiki Cactus_2011: una
    //    textura para los lados verticales, OTRA para el superior y una
    //    TERCERA para el inferior «que parece una versión simplificada
    //    de los troncos»). LATERAL: verde cactus con ruido + espinas
    //    claras en los bordes verticales + nervios; SUPERIOR: verde
    //    más claro con anillos; INFERIOR: verde oscuro simplificado
    //    (patrón tronco). Rng 5206/5207/5208 (patrón: valla 5201,
    //    barras 5202, escalera 5203, trampilla 5204, portón 5205). --
    {
        let mut rng = Rng::new(5206);
        for y in 0..TILE {
            for x in 0..TILE {
                let n = rng.range(-8, 8);
                let mut r = 8 + n / 3;
                let mut g = 122 + n;
                let mut b = 38 + n / 3;
                // Bordes verticales más oscuros (el costado del cactus).
                if x < 2 || x > 13 {
                    r += 6;
                    g -= 28;
                    b += 8;
                }
                // Nervio vertical central claro.
                if x == 7 || x == 8 {
                    g += 14;
                }
                // Espinas: puntos claros dispersos (patrón determinista).
                let spine = (x * 5 + y * 3) % 11 == 0 && x > 2 && x < 13;
                if spine {
                    r += 90;
                    g += 80;
                    b += 70;
                }
                set_px(&mut buf, tile::CACTUS_SIDE, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }
    {
        let mut rng = Rng::new(5207);
        for y in 0..TILE {
            for x in 0..TILE {
                let n = rng.range(-6, 6);
                let mut r = 22 + n / 3;
                let mut g = 142 + n;
                let b = 52 + n / 3;
                // Anillos concéntricos simplificados (distancia al centro).
                let d = ((x as i32 - 8) * (x as i32 - 8) + (y as i32 - 8) * (y as i32 - 8)) as u16;
                if d < 16 || (d > 60 && d < 80) {
                    g += 16;
                    r += 8;
                }
                set_px(&mut buf, tile::CACTUS_TOP, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }
    {
        let mut rng = Rng::new(5208);
        for y in 0..TILE {
            for x in 0..TILE {
                let n = rng.range(-6, 6);
                // Inferior: «versión simplificada de los troncos» —
                // verde oscuro con un anillo central vago.
                let r = 14 + n / 3;
                let mut g = 92 + n;
                let b = 30 + n / 3;
                let d = ((x as i32 - 8) * (x as i32 - 8) + (y as i32 - 8) * (y as i32 - 8)) as u16;
                if d < 25 {
                    g += 12;
                }
                set_px(&mut buf, tile::CACTUS_BOTTOM, x, y, [clamp255(r), clamp255(g), clamp255(b), 255]);
            }
        }
    }

    // -- Fase 23: tiles clásicos de 1.0 (126..140). Recreación
    //    pixel-art ORIGINAL (sin assets de Mojang). --------------------
    // Sandstone: superior lisa con borde y grano; lateral con estratos.
    noise_tile(&mut buf, tile::SANDSTONE_TOP, [216, 198, 148], 9, 5321);
    for i in 0..TILE {
        set_px(&mut buf, tile::SANDSTONE_TOP, i, 0, [170, 152, 108, 255]);
        set_px(&mut buf, tile::SANDSTONE_TOP, i, 15, [170, 152, 108, 255]);
        set_px(&mut buf, tile::SANDSTONE_TOP, 0, i, [182, 164, 118, 255]);
        set_px(&mut buf, tile::SANDSTONE_TOP, 15, i, [182, 164, 118, 255]);
    }
    for y in 1..15u16 {
        for x in 1..15u16 {
            if (x + y * 3) % 11 == 0 {
                set_px(&mut buf, tile::SANDSTONE_TOP, x, y, [198, 180, 130, 255]);
            }
        }
    }
    noise_tile(&mut buf, tile::SANDSTONE_SIDE, [210, 190, 138], 8, 5322);
    for y in 0..TILE {
        let band = match y {
            0 | 15 => Some([158, 138, 96, 255]),
            3 | 4 => Some([198, 178, 126, 255]),
            8 => Some([166, 146, 102, 255]),
            11 => Some([188, 168, 118, 255]),
            _ => None,
        };
        if let Some(c) = band {
            for x in 0..TILE {
                if y == 3 || y == 4 {
                    if (x as i32 + (y as i32) * 2) % 5 == 0 {
                        continue;
                    }
                }
                set_px(&mut buf, tile::SANDSTONE_SIDE, x, y, c);
            }
        }
    }
    // Arcilla: gris azulada con motas y grietas suaves.
    noise_tile(&mut buf, tile::CLAY, [158, 166, 178], 10, 5323);
    {
        let mut rng = Rng::new(5324);
        for _ in 0..18 {
            let x = rng.range(1, 14) as u16;
            let y = rng.range(1, 14) as u16;
            set_px(&mut buf, tile::CLAY, x, y, [132, 140, 154, 255]);
        }
        for _ in 0..6 {
            let x = rng.range(2, 13) as u16;
            let y = rng.range(2, 13) as u16;
            set_px(&mut buf, tile::CLAY, x, y, [184, 192, 204, 255]);
        }
    }
    // Ladrillos: aparejo rojo con juntas claras (dos hiladas alternas).
    noise_tile(&mut buf, tile::BRICKS, [150, 72, 56], 7, 5325);
    {
        let mortar = [196, 190, 176, 255];
        let dark = [112, 50, 40, 255];
        for y in 0..TILE {
            let joint_y = y == 0 || y == 7 || y == 8 || y == 15;
            for x in 0..TILE {
                if joint_y {
                    set_px(&mut buf, tile::BRICKS, x, y, mortar);
                } else {
                    let offset = if y < 8 { 0 } else { 4 };
                    if (x + offset) % 8 == 0 {
                        set_px(&mut buf, tile::BRICKS, x, y, mortar);
                    } else if (x + offset) % 8 == 1 || y == 1 || y == 9 {
                        set_px(&mut buf, tile::BRICKS, x, y, dark);
                    }
                }
            }
        }
    }
    // Hielo: cian pálido translúcido con brillos diagonales.
    noise_tile(&mut buf, tile::ICE, [150, 202, 232], 8, 5326);
    for y in 0..TILE {
        for x in 0..TILE {
            let d = x as i32 + y as i32;
            if d == 10 || d == 24 || d == 33 || (d == 18 && x > 4) {
                set_px(&mut buf, tile::ICE, x, y, [214, 240, 255, 255]);
            }
            if x < 2 || y < 2 || x > 13 || y > 13 {
                set_px(&mut buf, tile::ICE, x, y, [110, 164, 198, 255]);
            }
        }
    }
    // Micelio: superior gris-violeta con motas; lateral tierra con borde.
    noise_tile(&mut buf, tile::MYCELIUM_TOP, [128, 110, 134], 9, 5327);
    {
        let mut rng = Rng::new(5328);
        for _ in 0..28 {
            let x = rng.range(0, 15) as u16;
            let y = rng.range(0, 15) as u16;
            set_px(&mut buf, tile::MYCELIUM_TOP, x, y, [156, 136, 164, 255]);
        }
        for _ in 0..16 {
            let x = rng.range(0, 15) as u16;
            let y = rng.range(0, 15) as u16;
            set_px(&mut buf, tile::MYCELIUM_TOP, x, y, [98, 84, 108, 255]);
        }
    }
    noise_tile(&mut buf, tile::MYCELIUM_SIDE, [134, 96, 67], 8, 5329);
    for y in 0..TILE {
        for x in 0..TILE {
            let fringe = if y < 3 {
                true
            } else if y < 6 {
                ((x as i32 * 7 + y as i32 * 3) % 5) < 2
            } else {
                false
            };
            if fringe {
                let c = if y == 0 { [112, 96, 120, 255] } else { [128, 110, 134, 255] };
                set_px(&mut buf, tile::MYCELIUM_SIDE, x, y, c);
            }
        }
    }
    // Esponja: amarilla porosa con agujeros oscuros.
    noise_tile(&mut buf, tile::SPONGE, [202, 188, 72], 12, 5330);
    {
        let mut rng = Rng::new(5331);
        for _ in 0..34 {
            let x = rng.range(0, 15) as u16;
            let y = rng.range(0, 15) as u16;
            set_px(&mut buf, tile::SPONGE, x, y, [146, 132, 44, 255]);
            if x + 1 < TILE && rng.range(0, 1) == 0 {
                set_px(&mut buf, tile::SPONGE, x + 1, y, [120, 106, 34, 255]);
            }
        }
    }
    // Ladrillo de piedra con musgo / agrietado (basados en STONE_BRICK).
    noise_tile(&mut buf, tile::MOSSY_STONE_BRICK, [126, 126, 126], 7, 5332);
    noise_tile(&mut buf, tile::CRACKED_STONE_BRICK, [126, 126, 126], 7, 5333);
    for y in 0..TILE {
        let joint_y = y == 0 || y == 8 || y == 15;
        for x in 0..TILE {
            let offset = if y < 8 { 0 } else { 8 };
            let joint = joint_y || (x + offset) % 8 == 0;
            if joint {
                set_px(&mut buf, tile::MOSSY_STONE_BRICK, x, y, [76, 76, 76, 255]);
                set_px(&mut buf, tile::CRACKED_STONE_BRICK, x, y, [76, 76, 76, 255]);
            }
        }
    }
    {
        let mut rng = Rng::new(5334);
        for _ in 0..30 {
            let x = rng.range(0, 15) as u16;
            let y = rng.range(0, 15) as u16;
            set_px(&mut buf, tile::MOSSY_STONE_BRICK, x, y, [72, 122, 58, 255]);
            if x + 1 < TILE {
                set_px(&mut buf, tile::MOSSY_STONE_BRICK, x + 1, y, [92, 146, 70, 255]);
            }
        }
        for &(x, y) in &[(3u16, 2u16), (4, 3), (5, 4), (6, 5), (10, 10), (11, 11), (12, 12), (2, 11), (3, 12), (12, 4)] {
            set_px(&mut buf, tile::CRACKED_STONE_BRICK, x, y, [52, 52, 52, 255]);
        }
    }
    // TNT: lateral con barras rojas y banda blanca "TNT"; superior con
    // mecha; inferior con cuadrícula roja/negra.
    noise_tile(&mut buf, tile::TNT_SIDE, [180, 44, 36], 8, 5335);
    for y in 0..TILE {
        for x in 0..TILE {
            if x % 4 == 0 {
                set_px(&mut buf, tile::TNT_SIDE, x, y, [98, 24, 22, 255]);
            }
        }
    }
    for x in 0..TILE {
        for y in 5..11u16 {
            set_px(&mut buf, tile::TNT_SIDE, x, y, [236, 232, 220, 255]);
        }
    }
    // "TNT" en píxeles oscuros sobre la banda (5 columnas por letra).
    let letters: [[u8; 15]; 3] = [
        [1,1,1, 0,1,0, 0,0,1, 0,1,0, 0,1,0], // T (simplificado)
        [1,0,0, 1,1,0, 1,0,0, 1,0,0, 1,1,0], // N? no: dibujo libre legible
        [1,1,1, 0,1,0, 0,1,0, 0,1,0, 0,1,0],
    ];
    for (li, l) in letters.iter().enumerate() {
        let ox = 1 + li as u16 * 5;
        for row in 0..5u16 {
            for col in 0..3u16 {
                // letras estilizadas: T, N, T ocupan 3 px cada una
                let on = match li {
                    0 => row == 0 || col == 1,
                    1 => col == 0 || col == 2 || row == col,
                    _ => row == 0 || col == 1,
                };
                if on {
                    let _ = l[row as usize * 3 + col as usize];
                    set_px(&mut buf, tile::TNT_SIDE, ox + col, 6 + row, [32, 24, 24, 255]);
                }
            }
        }
    }
    noise_tile(&mut buf, tile::TNT_TOP, [164, 48, 38], 8, 5336);
    for y in 0..TILE {
        for x in 0..TILE {
            if x % 5 == 0 || y % 5 == 0 {
                set_px(&mut buf, tile::TNT_TOP, x, y, [96, 26, 22, 255]);
            }
        }
    }
    for y in 6..10u16 {
        for x in 6..10u16 {
            set_px(&mut buf, tile::TNT_TOP, x, y, [42, 34, 32, 255]);
        }
    }
    set_px(&mut buf, tile::TNT_TOP, 7, 5, [214, 196, 150, 255]);
    set_px(&mut buf, tile::TNT_TOP, 8, 4, [214, 196, 150, 255]);
    noise_tile(&mut buf, tile::TNT_BOTTOM, [164, 48, 38], 8, 5337);
    for i in 0..TILE {
        set_px(&mut buf, tile::TNT_BOTTOM, i, 7, [96, 26, 22, 255]);
        set_px(&mut buf, tile::TNT_BOTTOM, i, 8, [96, 26, 22, 255]);
        set_px(&mut buf, tile::TNT_BOTTOM, 7, i, [96, 26, 22, 255]);
        set_px(&mut buf, tile::TNT_BOTTOM, 8, i, [96, 26, 22, 255]);
    }
    // Caldero: hierro oscuro con remaches y borde superior claro.
    noise_tile(&mut buf, tile::CAULDRON_SIDE, [62, 64, 70], 7, 5338);
    for x in 0..TILE {
        set_px(&mut buf, tile::CAULDRON_SIDE, x, 0, [112, 116, 124, 255]);
        set_px(&mut buf, tile::CAULDRON_SIDE, x, 1, [86, 90, 98, 255]);
        set_px(&mut buf, tile::CAULDRON_SIDE, x, 14, [38, 40, 44, 255]);
        set_px(&mut buf, tile::CAULDRON_SIDE, x, 15, [30, 32, 36, 255]);
    }
    for &(x, y) in &[(2u16, 4u16), (13, 4), (2, 11), (13, 11)] {
        set_px(&mut buf, tile::CAULDRON_SIDE, x, y, [146, 150, 158, 255]);
    }
    for y in 0..TILE {
        for x in 0..TILE {
            let rim = x < 2 || x > 13 || y < 2 || y > 13;
            let c = if rim {
                [92, 96, 104, 255]
            } else if x < 5 || x > 10 || y < 5 || y > 10 {
                [66, 70, 78, 255]
            } else {
                [34, 38, 46, 255]
            };
            set_px(&mut buf, tile::CAULDRON_TOP, x, y, c);
        }
    }

    buf
}

/// Construye la textura del atlas (filtro Nearest para pixel-art nítido).
pub fn build_atlas() -> Texture2D {
    let buf = generate_atlas();
    let tex = Texture2D::from_rgba8(ATLAS_W, ATLAS_H, &buf);
    tex.set_filter(FilterMode::Nearest);
    tex
}

/// Corazones del HUD de vida: máscara 9x9 en estilo pixel-art (recreación
/// original del corazón de Minecraft, sin assets con copyright).
pub const HEART_W: u16 = 9;
pub const HEART_H: u16 = 9;

/// Máscara del corazón (1 = píxel encendido). Fila 0 arriba.
const HEART_MASK: [[u8; HEART_W as usize]; HEART_H as usize] = [
    [0, 1, 1, 0, 0, 0, 1, 1, 0],
    [1, 1, 1, 1, 0, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 1, 1, 1, 1, 1, 1, 1, 0],
    [0, 0, 1, 1, 1, 1, 1, 0, 0],
    [0, 0, 0, 1, 1, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 0],
];

/// Buffer RGBA del texto de corazones: 27x9 con tres tiles de 9x9
/// [lleno, medio (izquierda roja), vacío]. Puro y testeable sin GL.
pub fn generate_hearts_buffer() -> Vec<u8> {
    generate_hearts_buffer_color([230, 20, 20])
}

/// Variante con color propio (Fase 17A; wiki Hardcore trivia: «the
/// heart icons of the life gauge are different» — el clon los pinta
/// en DORADO, relleno documentado: la wiki no da imagen de
/// referencia). Mismo buffer, solo cambia el color de relleno.
pub fn generate_hearts_buffer_color(fill: [u8; 3]) -> Vec<u8> {
    let red = fill;
    let dark = [58u8, 58, 58];
    let shine = [255u8, 255, 255];
    let mut buf = vec![0u8; (HEART_W as usize * 3 * HEART_H as usize) * 4];
    for tile in 0..3u16 {
        for y in 0..HEART_H {
            for x in 0..HEART_W {
                let on = HEART_MASK[y as usize][x as usize] == 1;
                let px = if !on {
                    [0u8, 0, 0]
                } else {
                    // Tile 0: lleno. Tile 1: medio (cols 0-3 rojas, 4-8 oscuras).
                    // Tile 2: vacío (oscura). Brillo blanco arriba a la izquierda.
                    let is_red = match tile {
                        0 => true,
                        1 => x < 4,
                        _ => false,
                    };
                    if is_red && y == 1 && x == 1 {
                        shine
                    } else if is_red {
                        red
                    } else {
                        dark
                    }
                };
                let i = ((y * HEART_W * 3 + tile * HEART_W + x) as usize) * 4;
                buf[i] = px[0];
                buf[i + 1] = px[1];
                buf[i + 2] = px[2];
                buf[i + 3] = if on { 255 } else { 0 };
            }
        }
    }
    buf
}

/// Texto de corazones para el HUD (filtro Nearest, igual que el atlas).
pub fn build_hearts_texture() -> Texture2D {
    let buf = generate_hearts_buffer();
    let tex = Texture2D::from_rgba8(HEART_W * 3, HEART_H, &buf);
    tex.set_filter(FilterMode::Nearest);
    tex
}

/// Corazones DORADOS del modo hardcore (Fase 17A; wiki Hardcore
/// trivia: los iconos de vida son DISTINTOS — relleno documentado).
pub fn build_hearts_texture_gold() -> Texture2D {
    let buf = generate_hearts_buffer_color([255, 195, 40]);
    let tex = Texture2D::from_rgba8(HEART_W * 3, HEART_H, &buf);
    tex.set_filter(FilterMode::Nearest);
    tex
}

/// Escudos del HUD de armadura (Fase 16B; wiki Armor 2011: "Armor adds
/// extra protection via a separate health bar that reaches 10 armor
/// points"): máscara 9x9 en estilo pixel-art — recreación ORIGINAL de
/// un escudo (sin assets con copyright).
pub const ARMOR_W: u16 = 9;
pub const ARMOR_H: u16 = 9;

/// Máscara del escudo (1 = píxel encendido). Fila 0 arriba.
const ARMOR_MASK: [[u8; ARMOR_W as usize]; ARMOR_H as usize] = [
    [0, 1, 1, 1, 1, 1, 1, 1, 0],
    [1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1],
    [0, 1, 1, 1, 1, 1, 1, 1, 0],
    [0, 1, 1, 1, 1, 1, 1, 1, 0],
    [0, 0, 1, 1, 1, 1, 1, 0, 0],
    [0, 0, 0, 1, 1, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 0, 0, 0, 0],
];

/// Buffer RGBA del texto de escudos: 27x9 con tres tiles de 9x9
/// [lleno, medio (izquierda encendida), vacío]. Puro y testeable sin
/// GL (mismo patrón que los corazones/muslos).
pub fn generate_armor_buffer() -> Vec<u8> {
    let silver = [222u8, 222, 222];
    let dark = [58u8, 58, 58];
    let shine = [255u8, 255, 255];
    let mut buf = vec![0u8; (ARMOR_W as usize * 3 * ARMOR_H as usize) * 4];
    for tile in 0..3u16 {
        for y in 0..ARMOR_H {
            for x in 0..ARMOR_W {
                let on = ARMOR_MASK[y as usize][x as usize] == 1;
                let px = if !on {
                    [0u8, 0, 0]
                } else {
                    // Tile 0: lleno. Tile 1: medio (cols 0-3 encendidas).
                    // Tile 2: vacío (oscura). Brillo blanco arriba-izq.
                    let lit = match tile {
                        0 => true,
                        1 => x < 4,
                        _ => false,
                    };
                    if lit && y == 1 && x == 1 {
                        shine
                    } else if lit {
                        silver
                    } else {
                        dark
                    }
                };
                let i = ((y * ARMOR_W * 3 + tile * ARMOR_W + x) as usize) * 4;
                buf[i] = px[0];
                buf[i + 1] = px[1];
                buf[i + 2] = px[2];
                buf[i + 3] = if on { 255 } else { 0 };
            }
        }
    }
    buf
}

/// Texto de escudos para el HUD (filtro Nearest, igual que el atlas).
pub fn build_armor_texture() -> Texture2D {
    let buf = generate_armor_buffer();
    let tex = Texture2D::from_rgba8(ARMOR_W * 3, ARMOR_H, &buf);
    tex.set_filter(FilterMode::Nearest);
    tex
}

/// Muslos del HUD de hambre (Fase 9; wiki Hunger): máscara 9x9 en estilo
/// pixel-art (recreación original del muslo de Minecraft: carne marrón
/// arriba-derecha + hueso blanco abajo-izquierda, sin assets con
/// copyright).
pub const HUNGER_W: u16 = 9;
pub const HUNGER_H: u16 = 9;

/// Máscara del muslo (1 = píxel encendido). Fila 0 arriba.
const HUNGER_MASK: [[u8; HUNGER_W as usize]; HUNGER_H as usize] = [
    [0, 0, 0, 0, 1, 1, 1, 0, 0],
    [0, 0, 0, 1, 1, 1, 1, 1, 0],
    [0, 0, 1, 1, 1, 1, 1, 1, 0],
    [0, 1, 1, 1, 1, 1, 1, 0, 0],
    [1, 1, 1, 1, 1, 1, 0, 0, 0],
    [1, 1, 1, 1, 1, 0, 0, 0, 0],
    [0, 1, 1, 1, 0, 0, 0, 0, 0],
    [0, 0, 1, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 0, 0],
];

/// Buffer RGBA del texto de muslos: 27x9 con tres tiles de 9x9
/// [lleno, medio (izquierda encendida), vacío]. Puro y testeable sin GL.
pub fn generate_hunger_buffer() -> Vec<u8> {
    let meat = [170u8, 102, 52];
    let meat_light = [206, 134, 76];
    let bone = [235u8, 228, 210];
    let dark = [58u8, 58, 58];
    let mut buf = vec![0u8; (HUNGER_W as usize * 3 * HUNGER_H as usize) * 4];
    for tile in 0..3u16 {
        for y in 0..HUNGER_H {
            for x in 0..HUNGER_W {
                let on = HUNGER_MASK[y as usize][x as usize] == 1;
                let px = if !on {
                    [0u8, 0, 0]
                } else {
                    // Tile 0: lleno. Tile 1: medio (cols 0-3 encendidas).
                    // Tile 2: vacío (oscura).
                    let lit = match tile {
                        0 => true,
                        1 => x < 4,
                        _ => false,
                    };
                    if !lit {
                        dark
                    } else {
                        // Hueso: diagonal inferior-izquierda de la máscara.
                        let is_bone = (y >= 4 && x <= 4) || (y == 7 && x == 2);
                        if is_bone {
                            bone
                        } else if x + y <= 7 {
                            meat_light
                        } else {
                            meat
                        }
                    }
                };
                let i = ((y * HUNGER_W * 3 + tile * HUNGER_W + x) as usize) * 4;
                buf[i] = px[0];
                buf[i + 1] = px[1];
                buf[i + 2] = px[2];
                buf[i + 3] = if on { 255 } else { 0 };
            }
        }
    }
    buf
}

/// Texto de muslos para el HUD (filtro Nearest, igual que el atlas).
pub fn build_hunger_texture() -> Texture2D {
    let buf = generate_hunger_buffer();
    let tex = Texture2D::from_rgba8(HUNGER_W * 3, HUNGER_H, &buf);
    tex.set_filter(FilterMode::Nearest);
    tex
}

/// Rectángulo en píxeles de un tile del atlas (x, y, w, h), útil para dibujar
/// iconos del hotbar con `draw_texture_ex` + `source`.
pub fn tile_pixel_rect(index: usize) -> (f32, f32, f32, f32) {
    let (ox, oy) = tile_origin(index);
    (ox as f32, oy as f32, TILE as f32, TILE as f32)
}

// ---------------------------------------------------------------------------
// Iconos de ítems no-bloque (Fase 4 + Fase 6 + Fase 9 + Fase 10 + Fase 11):
// rejilla 4x11 de sprites 16x16 con fondo transparente. Índices (ver
// `items::NON_BLOCK_ITEMS_TABLE`): 0=Coal, 1=Diamond, 2=Apple, 3=Stick,
// 4=Iron Ingot, 5..20 = herramientas (madera, piedra, hierro, diamante ×
// pico, hacha, pala, espada), 21..28 = comida (Fase 9; wiki Food),
// 29..37 = drops de mobs y cría (Fase 10; wiki Mob/Breeding/Shears),
// 38..40 = cubos (Fase 11; wiki Bucket). Recreaciones pixel-art originales.
// ---------------------------------------------------------------------------

/// Columnas/filas de la rejilla de iconos de ítems (4x11 desde la Fase 11:
/// 44 huecos para los 41 ítems no-bloque).
pub const ITEM_ICON_COLS: u16 = 4;
/// Filas de la rejilla de iconos (4x16 = 64 huecos para los 62 ítems
/// definidos — la Fase 12B añadió la vagoneta, la vagoneta con horno y el
/// lingote de oro; la Fase 12C la vagoneta con cofre; la 13D lágrima de
/// Ghast, vara de Blaze y pepita de oro; la 14A perla de Ender, polvo de
/// Blaze y ojo de Ender; la 15A lapislazuli, papel, libro y azúcar; la
/// 15B las 18 bebidas/reactivos de brewing (Glass Bottle, Water Bottle,
/// Spider Eye y 15 pociones); la 15C las 15 splash (retort + gotas,
/// iconos 84-98); la 16A el Bow (icono 99 — 4x25 llena); la 16B las 16
/// armaduras (iconos 100-115 — 4x29 llena); la 16C la Poción de
/// Curación + splash (116-117), Glistering Melon (118), Bowl (119),
/// estofado (120), rodaja de melón (121), semillas (122) y Bone Meal
/// (123) — 4x31 = 124 celdas, rejilla LLENA); la 16D la Slimeball
/// (124) y la 16F la Snowball (125) — 4x32 = 128 celdas, 126 usadas;
/// la 17B los 11 discos de música (126-136) — 4x35 = 140 celdas, 137
/// usadas. La 18A las 5 azadas (137-141) y las semillas (142) —
/// ITEM_ICON_ROWS 35→36 (4x36 = 144 celdas, 143 usadas). La 18B el
/// cubo de leche (143) y el pastel (144) — ITEM_ICON_ROWS 36→37
/// (4x37 = 148 celdas, 145 usadas). La 18C la caña de pescar (145),
/// el pescado crudo (146) y el cocido (147) — 4x37 = 148 celdas,
/// rejilla LLENA (148 usadas; SIN nueva fila). La 18D la silla (148)
/// — ITEM_ICON_ROWS 37→38 (4x38 = 152 celdas, 149 usadas).
/// Fase 19: +5 iconos de decoración (149-153: pumpkin,
/// jack-o-lantern, rose, dandelion, pumpkin seeds — primera plaza
/// de la fila 39) — ITEM_ICON_ROWS 38→39 (4x39 = 156 celdas,
/// 154 usadas). Fase 20: +3 iconos de barreras (154-156: fence,
/// iron bars, glass pane — primera plaza de la fila 40) —
/// ITEM_ICON_ROWS 39→40 (4x40 = 160 celdas, 157 usadas). Fase 21A:
/// +1 icono de escalera (157 — segunda plaza de la fila 40; 158
/// usadas ≤ 160, SIN nueva fila). Fase 21B: +2 iconos (158 trampilla,
/// 159 portón — fila 40; 160 usadas = 160, rejilla LLENA). Fase 22A:
/// +15 iconos (160 cactus, 161-174 los 14 tintes nuevos — filas
/// 41-44) — ITEM_ICON_ROWS 40→44 (4×44 = 176 celdas, 175 usadas).
/// Fase 22B: +15 iconos de lana de colores (175-189 — filas 44-47;
/// 190 usadas ≤ 192) — ITEM_ICON_ROWS 44→48. Mejora 2: +18 iconos
/// (190-207: reactivos y 16 pociones nuevas) — ITEM_ICON_ROWS 48→52
/// (4×52 = 208 celdas, 208 usadas EXACTAS).
pub const ITEM_ICON_ROWS: u16 = 57;
/// Anchura/altura del atlas de iconos en píxeles.
pub const ITEM_ICONS_W: u16 = ITEM_ICON_COLS * TILE; // 64
pub const ITEM_ICONS_H: u16 = ITEM_ICON_ROWS * TILE; // 720

/// Origen (px) del icono `index` en la rejilla de ítems.
#[inline]
fn item_icon_origin(index: usize) -> (u16, u16) {
    let col = (index as u16) % ITEM_ICON_COLS;
    let row = (index as u16) / ITEM_ICON_COLS;
    (col * TILE, row * TILE)
}

/// Escribe un píxel RGBA en el icono `index` de la rejilla de ítems.
#[inline]
fn set_item_px(buf: &mut [u8], index: usize, x: u16, y: u16, c: [u8; 4]) {
    let (ox, oy) = item_icon_origin(index);
    let px = ox + x;
    let py = oy + y;
    if px >= ITEM_ICONS_W || py >= ITEM_ICONS_H {
        return;
    }
    let i = ((py as usize) * (ITEM_ICONS_W as usize) + (px as usize)) * 4;
    buf[i..i + 4].copy_from_slice(&c);
}

/// Distancia cuadrada desde (x,y) al centro del tile (útil para formas
/// redondas/rombos en 16x16).
#[inline]
fn d2(x: i32, y: i32) -> i32 {
    let dx = x - 8;
    let dy = y - 8;
    dx * dx + dy * dy
}

/// Genera el buffer RGBA de los iconos de ítems (64x160, fondo transparente).
/// Puro y testeable sin OpenGL, igual que el atlas de bloques.
pub fn generate_item_icons_buffer() -> Vec<u8> {
    let mut buf = vec![0u8; (ITEM_ICONS_W as usize) * (ITEM_ICONS_H as usize) * 4];

    // -- Coal (0): masa irregular negra con brillos --
    {
        let mut rng = Rng::new(501);
        for y in 0..TILE {
            for x in 0..TILE {
                // Masa ovalada con ruido en el borde.
                let r2 = d2(x as i32, y as i32);
                let edge = 30 + rng.range(-4, 4);
                if r2 <= edge {
                    let v = 24 + rng.range(0, 26);
                    set_item_px(&mut buf, 0, x, y, [clamp255(v), clamp255(v), clamp255(v), 255]);
                }
            }
        }
        // Brillos.
        for &(x, y) in &[(5, 5), (6, 5), (5, 6), (10, 9)] {
            set_item_px(&mut buf, 0, x, y, [120, 120, 120, 255]);
        }
    }

    // -- Diamond (1): gema cian en forma de rombo --
    {
        for y in 0..TILE {
            for x in 0..TILE {
                // Rombo: |x-7.5| + |y-7.5| <= 5.5 con jitter.
                let dx = (x as f32 - 7.5).abs();
                let dy = (y as f32 - 7.5).abs();
                if dx + dy <= 5.5 {
                    let mut c = [96, 224, 224, 255u8];
                    // Facetas: el cuadrante superior-izq más claro.
                    if x < 8 && y < 8 {
                        c = [150, 240, 240, 255];
                    } else if x >= 8 && y >= 8 {
                        c = [64, 190, 190, 255];
                    }
                    set_item_px(&mut buf, 1, x, y, c);
                }
            }
        }
        // Brillo blanco.
        set_item_px(&mut buf, 1, 5, 5, [255, 255, 255, 255]);
        set_item_px(&mut buf, 1, 6, 5, [255, 255, 255, 255]);
    }

    // -- Apple (2): círculo rojo + tallo marrón + hoja verde --
    {
        for y in 0..TILE {
            for x in 0..TILE {
                // Círculo centrado en (7.5, 9.5) radio 5.
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 9.5;
                if dx * dx + dy * dy <= 25.0 {
                    let mut c = [216, 40, 40, 255u8];
                    if dx < -1.0 && dy < -1.0 {
                        c = [240, 90, 90, 255]; // brillo superior-izq
                    }
                    set_item_px(&mut buf, 2, x, y, c);
                }
            }
        }
        // Tallo.
        set_item_px(&mut buf, 2, 8, 3, [110, 80, 50, 255]);
        set_item_px(&mut buf, 2, 8, 4, [110, 80, 50, 255]);
        // Hoja.
        set_item_px(&mut buf, 2, 9, 3, [80, 160, 60, 255]);
        set_item_px(&mut buf, 2, 10, 3, [80, 160, 60, 255]);
        set_item_px(&mut buf, 2, 9, 2, [80, 160, 60, 255]);
    }

    // -- Stick (3): palo marrón diagonal --
    {
        for k in 0..10u16 {
            let x = 3 + k;
            let y = 12 - k;
            let c = if k % 2 == 0 {
                [150, 110, 60, 255]
            } else {
                [120, 86, 46, 255]
            };
            set_item_px(&mut buf, 3, x, y, c);
            set_item_px(&mut buf, 3, x + 1, y, c); // grosor 2
        }
    }

    // -- Iron Ingot (4): lingote metálico trapezoide (Fase 6; se funde en
    // el horno — Fase 7) --
    {
        for y in 5..=10u16 {
            let (x0, x1) = match y {
                5 => (5, 10),
                6..=9 => (3, 12),
                _ => (4, 11),
            };
            for x in x0..=x1 {
                let c = if y == 5 {
                    [245, 245, 245, 255]
                } else if y == 10 {
                    [170, 170, 170, 255]
                } else {
                    [216, 216, 216, 255]
                };
                set_item_px(&mut buf, 4, x, y, c);
            }
        }
        set_item_px(&mut buf, 4, 5, 6, [255, 255, 255, 255]); // brillo
    }

    // -- Herramientas (5..20, Fase 6): mango diagonal + cabeza por tipo,
    // con la paleta del material. Orden de `items::TOOLS`: por material
    // (madera, piedra, hierro, diamante) y por tipo (pico, hacha, pala,
    // espada), igual que los índices de `items::NON_BLOCK_ITEMS_TABLE`.
    for icon in 5..=20usize {
        // (base, luz, sombra) del material.
        let mat = match (icon - 5) / 4 {
            0 => ([146, 110, 60, 255], [176, 138, 84, 255], [110, 82, 44, 255]),
            1 => ([125, 125, 125, 255], [155, 155, 155, 255], [95, 95, 95, 255]),
            2 => ([216, 216, 216, 255], [245, 245, 245, 255], [170, 170, 170, 255]),
            _ => ([96, 224, 224, 255], [160, 244, 244, 255], [64, 190, 190, 255]),
        };
        match (icon - 5) % 4 {
            0 => {
                // Pico: dibujo propio completo (mango diagonal + cabeza
                // en arco con cuernos); ya no usa el mango corto común.
                draw_pick_head(&mut buf, icon, mat.0, mat.1, mat.2);
            }
            1 => {
                draw_tool_handle(&mut buf, icon);
                draw_axe_head(&mut buf, icon, mat.0, mat.1, mat.2);
            }
            2 => {
                draw_tool_handle(&mut buf, icon);
                draw_shovel_head(&mut buf, icon, mat.0, mat.1, mat.2);
            }
            _ => draw_sword(&mut buf, icon, mat.0, mat.1, mat.2),
        }
    }

    // -- Comida (21..28, Fase 9; wiki Food): recreaciones pixel-art
    // originales. Patrones: hogaza con cortes (pan), blobs con veta de
    // grasa (carnes), muslo con hueso (pollo) y blob verdoso con manchas
    // (carne podrida). --
    {
        // Bread (21): hogaza horizontal, miga clara y costra oscura.
        for y in 4..=11u16 {
            let (x0, x1) = if y == 4 || y == 11 { (4, 11) } else { (3, 12) };
            for x in x0..=x1 {
                let c = if y <= 5 {
                    [224, 176, 100, 255] // borde superior claro
                } else if y >= 10 {
                    [156, 106, 50, 255] // costra inferior
                } else {
                    [198, 144, 74, 255] // miga
                };
                set_item_px(&mut buf, 21, x, y, c);
            }
        }
        // Tres cortes diagonales sobre la hogaza.
        for &(cx, cy) in &[(4, 6), (7, 6), (10, 6)] {
            for k in 0..2u16 {
                set_item_px(&mut buf, 21, cx + k, cy + k, [136, 90, 42, 255]);
            }
        }

        // Carnes (blob con veta de grasa): cruda rosa, cocada tostada.
        draw_meat_blob(
            &mut buf,
            22,
            [226, 140, 140, 255],
            [244, 178, 178, 255],
            [188, 104, 104, 255],
            701,
        );
        draw_meat_blob(
            &mut buf,
            23,
            [186, 112, 66, 255],
            [214, 146, 96, 255],
            [142, 80, 44, 255],
            702,
        );
        draw_meat_blob(
            &mut buf,
            24,
            [200, 76, 76, 255],
            [228, 116, 116, 255],
            [156, 52, 52, 255],
            703,
        );
        draw_meat_blob(
            &mut buf,
            25,
            [150, 84, 52, 255],
            [184, 116, 76, 255],
            [110, 58, 34, 255],
            704,
        );

        // Pollo crudo/cocinado (26/27): muslo con el hueso asomando.
        draw_drumstick(
            &mut buf,
            26,
            [228, 198, 128, 255],
            [244, 222, 168, 255],
        );
        draw_drumstick(
            &mut buf,
            27,
            [198, 144, 70, 255],
            [226, 176, 104, 255],
        );

        // Rotten Flesh (28): blob verdoso con manchas oscuras.
        draw_meat_blob(
            &mut buf,
            28,
            [126, 118, 66, 255],
            [156, 148, 92, 255],
            [88, 82, 44, 255],
            705,
        );
        for &(x, y) in &[(5, 6), (9, 9), (7, 11), (11, 6)] {
            set_item_px(&mut buf, 28, x, y, [64, 60, 32, 255]);
        }
    }

    // -- Drops de mobs y cría (29..38, Fase 10; wiki Mob/Breeding/Shears):
    // recreaciones pixel-art originales. --
    {
        // String (29): hilo ondulado claro con giro más oscuro.
        let thread = [228, 228, 224, 255];
        let twist = [176, 176, 172, 255];
        for k in 0..10u16 {
            let x = 3 + k;
            let y = 12 - k;
            set_item_px(&mut buf, 29, x, y, thread);
            if k % 3 == 1 {
                set_item_px(&mut buf, 29, x + 1, y, twist);
            }
            if k % 3 == 2 {
                set_item_px(&mut buf, 29, x, y + 1, twist);
            }
        }

        // Gunpowder (30): polvo gris en montón irregular con brillos.
        {
            let mut rng = Rng::new(801);
            for y in 0..TILE {
                for x in 0..TILE {
                    let r2 = d2(x as i32, y as i32);
                    let edge = 26 + rng.range(-4, 4);
                    if r2 <= edge {
                        let v = 108 + rng.range(0, 40);
                        set_item_px(&mut buf, 30, x, y, [clamp255(v), clamp255(v), clamp255(v + 8), 255]);
                    }
                }
            }
            for &(x, y) in &[(6, 6), (9, 8), (7, 10)] {
                set_item_px(&mut buf, 30, x, y, [178, 178, 186, 255]);
            }
        }

        // Bone (31): hueso blanco diagonal con perillas en los extremos.
        {
            let bone = [236, 232, 214, 255];
            let dark = [196, 188, 166, 255];
            for k in 0..6u16 {
                set_item_px(&mut buf, 31, 5 + k, 10 - k, bone);
                set_item_px(&mut buf, 31, 6 + k, 10 - k, if k % 2 == 0 { bone } else { dark });
            }
            // Perillas (dos bolitas en cada extremo).
            for &(x, y) in &[(3, 10), (4, 11), (3, 11), (4, 10)] {
                set_item_px(&mut buf, 31, x, y, bone);
            }
            for &(x, y) in &[(11, 4), (12, 5), (11, 5), (12, 4)] {
                set_item_px(&mut buf, 31, x, y, bone);
            }
        }

        // Arrow (32): flecha diagonal: varilla + punta + plumas.
        {
            let shaft = [150, 110, 60, 255];
            let head = [200, 200, 208, 255];
            let fletch = [236, 236, 232, 255];
            for k in 0..8u16 {
                set_item_px(&mut buf, 32, 4 + k, 11 - k, shaft);
            }
            // Punta (esquina superior-derecha).
            set_item_px(&mut buf, 32, 12, 3, head);
            set_item_px(&mut buf, 32, 13, 2, head);
            set_item_px(&mut buf, 32, 12, 2, head);
            set_item_px(&mut buf, 32, 11, 3, head);
            // Plumas (esquina inferior-izquierda).
            for &(x, y) in &[(3, 11), (2, 12), (3, 12), (4, 12), (3, 13)] {
                set_item_px(&mut buf, 32, x, y, fletch);
            }
        }

        // Feather (33): pluma blanca en diagonal con caña gris.
        {
            let white = [240, 240, 236, 255];
            let shade = [206, 206, 200, 255];
            let quill = [150, 150, 146, 255];
            for k in 0..10u16 {
                let x = 3 + k;
                let y = 12 - k;
                set_item_px(&mut buf, 33, x, y, quill);
                if k > 0 && k < 9 {
                    set_item_px(&mut buf, 33, x - 1, y, white);
                    if k % 2 == 0 {
                        set_item_px(&mut buf, 33, x - 2, y, shade);
                    }
                    set_item_px(&mut buf, 33, x, y - 1, white);
                    if k % 2 == 1 {
                        set_item_px(&mut buf, 33, x, y - 2, shade);
                    }
                }
            }
        }

        // Egg (34): huevo crema con motas marrones.
        {
            for y in 0..TILE {
                for x in 0..TILE {
                    let dx = (x as f32 - 8.0) / 4.2;
                    let dy = (y as f32 - 8.8) / 5.4;
                    if dx * dx + dy * dy <= 1.0 {
                        let mut c = [232, 222, 198, 255u8];
                        if x < 8 && y < 8 {
                            c = [244, 236, 216, 255]; // brillo
                        }
                        set_item_px(&mut buf, 34, x, y, c);
                    }
                }
            }
            for &(x, y) in &[(6, 7), (10, 10), (8, 12)] {
                set_item_px(&mut buf, 34, x, y, [188, 164, 128, 255]);
            }
        }

        // Leather (35): piel marrón con bordes irregulares.
        {
            let mut rng = Rng::new(802);
            for y in 0..TILE {
                for x in 0..TILE {
                    let edge = rng.range(-1, 2);
                    let xi = x as i32;
                    let yi = y as i32;
                    if xi >= 3 + edge.max(0) && xi <= 12 + edge.min(0) && yi >= 3 && yi <= 12 {
                        let mut c = [166, 120, 74, 255u8];
                        if xi >= 5 && xi <= 10 && yi >= 5 && yi <= 10 {
                            c = [196, 152, 104, 255]; // centro claro
                        }
                        if xi <= 4 || yi <= 4 {
                            c = [140, 98, 58, 255]; // borde oscuro
                        }
                        set_item_px(&mut buf, 35, x, y, c);
                    }
                }
            }
        }

        // Wheat (36): espiga dorada con granos a los lados del tallo.
        {
            let gold = [212, 176, 74, 255];
            let light = [238, 206, 110, 255];
            let stalk = [156, 132, 56, 255];
            // Tallo vertical.
            for y in 5..14u16 {
                set_item_px(&mut buf, 36, 8, y, stalk);
            }
            // Granos: pares diagonales a lo largo de la espiga.
            for &(x, y) in &[(7, 4), (9, 4), (6, 6), (10, 6), (7, 8), (9, 8), (6, 10), (10, 10)] {
                set_item_px(&mut buf, 36, x, y, gold);
                set_item_px(&mut buf, 36, x, y - 1, light);
            }
            set_item_px(&mut buf, 36, 8, 3, light);
        }

        // Shears (37): tijeras: dos hojas grises cruzadas en X + mangos.
        {
            let blade = [204, 204, 212, 255];
            let edge = [140, 140, 150, 255];
            let handle = [96, 96, 104, 255];
            // Hoja 1: diagonal superior-izquierda -> centro.
            for k in 0..6u16 {
                set_item_px(&mut buf, 37, 4 + k, 3 + k, blade);
                set_item_px(&mut buf, 37, 5 + k, 3 + k, edge);
            }
            // Hoja 2: diagonal superior-derecha -> centro.
            for k in 0..6u16 {
                set_item_px(&mut buf, 37, 11 - k, 3 + k, blade);
                set_item_px(&mut buf, 37, 10 - k, 3 + k, edge);
            }
            // Mangos: hacia abajo-izquierda y abajo-derecha.
            for k in 0..4u16 {
                set_item_px(&mut buf, 37, 7 - k, 9 + k, handle);
                set_item_px(&mut buf, 37, 8 + k, 9 + k, handle);
            }
            // Remache central.
            set_item_px(&mut buf, 37, 7, 8, edge);
            set_item_px(&mut buf, 37, 8, 8, edge);
        }
    }

    // -- Cubos (Fase 11; wiki Bucket): vacío (38), con agua (39) y con
    //    lava (40). Recreación pixel-art ORIGINAL: cubo de metal con asa
    //    arqueada; los cubos con contenido llevan la superficie del fluido
    //    visible bajo el borde. El cubo de LECHE (143, Fase 18B) reutiliza
    //    [`draw_bucket`] con contenido blanco. --
    {
        draw_bucket(&mut buf, 38, None);
        draw_bucket(&mut buf, 39, Some([64, 116, 224, 255]));
        draw_bucket(&mut buf, 40, Some([230, 104, 18, 255]));
        // Brillos del contenido.
        for &(x, y) in &[(5, 6), (9, 7)] {
            set_item_px(&mut buf, 39, x, y, [132, 178, 246, 255]);
            set_item_px(&mut buf, 40, x, y, [255, 178, 52, 255]);
        }
    }

    // -- Fase 12 (redstone): iconos de los 8 ítems nuevos --

    // 41 Redstone (polvo): montón irregular rojo (wiki: la apariencia del
    // polvo se comparte con la pólvora y el azúcar).
    {
        let mut rng = Rng::new(511);
        for y in 0..TILE {
            for x in 0..TILE {
                let r2 = d2(x as i32, y as i32);
                let edge = 32 + rng.range(-5, 5);
                if r2 <= edge {
                    let v = rng.range(0, 60);
                    set_item_px(
                        &mut buf,
                        41,
                        x,
                        y,
                        [clamp255(168 + v), clamp255(24 + v / 3), clamp255(18 + v / 4), 255],
                    );
                }
            }
        }
        for &(x, y) in &[(5, 6), (9, 8), (7, 10)] {
            set_item_px(&mut buf, 41, x, y, [255, 120, 96, 255]);
        }
    }

    // 42 Antorcha de redstone: palo + llama roja.
    {
        for y in 7..15u16 {
            let c = if y % 2 == 0 {
                [146, 106, 56, 255]
            } else {
                [118, 84, 44, 255]
            };
            set_item_px(&mut buf, 42, 7, y, c);
            set_item_px(&mut buf, 42, 8, y, c);
        }
        for &(x, y) in &[(7, 4), (8, 4), (6, 5), (7, 5), (8, 5), (9, 5), (7, 6), (8, 6)] {
            set_item_px(&mut buf, 42, x, y, [255, 72, 58, 255]);
        }
        set_item_px(&mut buf, 42, 7, 5, [255, 170, 150, 255]);
        set_item_px(&mut buf, 42, 8, 5, [255, 170, 150, 255]);
        set_item_px(&mut buf, 42, 7, 3, [255, 120, 90, 255]);
    }

    // 43 Palanca: base de piedra + mango con perilla roja (ON).
    {
        for y in 10..15u16 {
            for x in 5..11u16 {
                let edge = x == 5 || x == 10 || y == 10 || y == 14;
                set_item_px(
                    &mut buf,
                    43,
                    x,
                    y,
                    if edge { [86, 86, 86, 255] } else { [122, 122, 122, 255] },
                );
            }
        }
        for k in 0..5u16 {
            set_item_px(&mut buf, 43, (8 + k as i32) as u16, 10 - k, [146, 106, 56, 255]);
            set_item_px(&mut buf, 43, (7 + k as i32) as u16, 10 - k, [118, 84, 44, 255]);
        }
        for &(x, y) in &[(12, 5), (11, 5), (12, 6)] {
            set_item_px(&mut buf, 43, x, y, [235, 60, 50, 255]);
        }
    }

    // 44 Botón de piedra: losa pequeña de piedra pulida.
    {
        for y in 5..11u16 {
            for x in 4..12u16 {
                let edge = x == 4 || x == 11 || y == 5 || y == 10;
                let c = if y == 5 {
                    [170, 170, 170, 255]
                } else if edge {
                    [90, 90, 90, 255]
                } else {
                    [135, 135, 135, 255]
                };
                set_item_px(&mut buf, 44, x, y, c);
            }
        }
    }

    // 45/46 Placas de presión: losa fina (madera / piedra) en perspectiva.
    {
        // Madera.
        for y in 8..12u16 {
            for x in 2..14u16 {
                let c = if y == 8 {
                    [196, 160, 104, 255]
                } else if y == 11 {
                    [104, 78, 44, 255]
                } else {
                    [164, 132, 82, 255]
                };
                set_item_px(&mut buf, 45, x, y, c);
            }
        }
        // Piedra.
        for y in 8..12u16 {
            for x in 2..14u16 {
                let c = if y == 8 {
                    [200, 200, 200, 255]
                } else if y == 11 {
                    [100, 100, 100, 255]
                } else {
                    [168, 168, 168, 255]
                };
                set_item_px(&mut buf, 46, x, y, c);
            }
        }
    }

    // 47 Puerta de madera: panel con dos cuadrantes y manija.
    {
        for y in 1..15u16 {
            for x in 4..12u16 {
                let edge = x == 4 || x == 11 || y == 1 || y == 14;
                let c = if edge {
                    [104, 78, 44, 255]
                } else {
                    [156, 122, 72, 255]
                };
                set_item_px(&mut buf, 47, x, y, c);
            }
        }
        // Partición horizontal de los dos paneles + manija.
        for x in 5..11u16 {
            set_item_px(&mut buf, 47, x, 7, [104, 78, 44, 255]);
        }
        set_item_px(&mut buf, 47, 9, 9, [70, 52, 30, 255]);
        set_item_px(&mut buf, 47, 10, 9, [70, 52, 30, 255]);
    }

    // 48 Repetidor de redstone: base con dos torres rojas encendidas.
    {
        for y in 6..13u16 {
            for x in 2..14u16 {
                let c = if y == 6 {
                    [110, 100, 92, 255]
                } else if y == 12 {
                    [56, 50, 46, 255]
                } else {
                    [84, 76, 70, 255]
                };
                set_item_px(&mut buf, 48, x, y, c);
            }
        }
        for &tx in &[4u16, 10] {
            for y in 4..9u16 {
                set_item_px(&mut buf, 48, tx, y, [118, 84, 44, 255]);
            }
            set_item_px(&mut buf, 48, tx, 3, [255, 72, 58, 255]);
            set_item_px(&mut buf, 48, tx, 4, [255, 170, 150, 255]);
        }
        for x in 5..10u16 {
            set_item_px(&mut buf, 48, x, 10, [255, 120, 90, 255]);
        }
    }

    // -- Fase 12B (raíles y vagonetas): iconos nuevos --

    // 49 Minecart (wiki Minecart, ítem data=328): vagoneta de hierro.
    draw_cart_icon(&mut buf, 49);

    // 50 Minecart with Furnace (wiki Minecart with Furnace, data=343):
    // horno con caja de fuego sobre la vagoneta (motor de carbón).
    {
        for y in 0..5u16 {
            for x in 4..13u16 {
                let c = if x == 4 || x == 12 || y == 0 {
                    [52, 52, 56, 255]
                } else {
                    [74, 74, 78, 255]
                };
                set_item_px(&mut buf, 50, x, y, c);
            }
        }
        // Caja de fuego (brillo naranja).
        for y in 2..4u16 {
            for x in 6..11u16 {
                let c = if y == 2 {
                    [255, 200, 60, 255]
                } else {
                    [255, 140, 30, 255]
                };
                set_item_px(&mut buf, 50, x, y, c);
            }
        }
        draw_cart_icon(&mut buf, 50);
    }

    // 51 Gold Ingot (wiki Gold Ingot): lingote trapezoide dorado (misma
    // forma que el lingote de hierro; se funde con el mineral de oro).
    {
        for y in 5..=10u16 {
            let (x0, x1) = match y {
                5 => (5, 10),
                6..=9 => (3, 12),
                _ => (4, 11),
            };
            for x in x0..=x1 {
                let c = if y == 5 {
                    [255, 240, 140, 255]
                } else if y == 10 {
                    [196, 158, 28, 255]
                } else {
                    [250, 216, 66, 255]
                };
                set_item_px(&mut buf, 51, x, y, c);
            }
        }
        set_item_px(&mut buf, 51, 5, 6, [255, 255, 200, 255]); // brillo
    }

    // 52 Minecart with Chest (wiki Minecart with Chest, data=342, Fase
    // 12C): cofre de madera sobre la vagoneta (mismo esquema que el
    // icono de la vagoneta con horno).
    {
        for y in 0..5u16 {
            for x in 4..13u16 {
                let c = if x == 4 || x == 12 || y == 0 {
                    [110, 78, 44, 255]
                } else {
                    [154, 112, 60, 255]
                };
                set_item_px(&mut buf, 52, x, y, c);
            }
        }
        // Banda oscura + herradura frontal (como la textura del cofre).
        for y in 2..4u16 {
            for x in 5..11u16 {
                set_item_px(&mut buf, 52, x, y, [96, 68, 38, 255]);
            }
        }
        for y in 2..4u16 {
            set_item_px(&mut buf, 52, 8, y, [178, 178, 184, 255]);
        }
        draw_cart_icon(&mut buf, 52);
    }

    // 53 Flint (Fase 13A; wiki Gravel: la grava suelta sílex con 10% de
    // probabilidad). Recreación original: esquirla gris angulosa con
    // faceta clara y borde oscuro.
    {
        let shard: [(u16, u16, u16); 9] = [
            (7, 3, 9),
            (6, 4, 10),
            (5, 5, 11),
            (4, 6, 11),
            (4, 7, 11),
            (5, 8, 10),
            (5, 9, 10),
            (6, 10, 9),
            (6, 11, 8),
        ];
        for &(y, x0, x1) in shard.iter() {
            for x in x0..=x1 {
                let c = if x == x0 {
                    [138, 138, 146, 255] // faceta iluminada
                } else if x == x1 || y >= 10 {
                    [62, 62, 68, 255] // borde oscuro
                } else {
                    [94, 94, 100, 255]
                };
                set_item_px(&mut buf, 53, x, y, c);
            }
        }
    }

    // 54 Flint and Steel (Fase 13A; wiki Flint and Steel, data=259):
    // batidor de acero (banda diagonal clara con mango) sobre una
    // esquirla de sílex oscura. Recreación original.
    {
        // Esquirla de sílex (abajo-izquierda, más oscura que el icono 53).
        let flint: [(u16, u16, u16); 5] = [
            (9, 3, 6),
            (10, 3, 7),
            (11, 4, 7),
            (12, 4, 6),
            (13, 5, 6),
        ];
        for &(y, x0, x1) in flint.iter() {
            for x in x0..=x1 {
                let c = if y == 9 {
                    [110, 110, 118, 255]
                } else {
                    [70, 70, 76, 255]
                };
                set_item_px(&mut buf, 54, x, y, c);
            }
        }
        // Batidor de acero: banda diagonal de 2 px de arriba-derecha a
        // abajo-izquierda + mango vertical en la punta superior.
        for t in 0..8u16 {
            let x = 12 - t;
            let y = 3 + t;
            if y > 13 {
                break;
            }
            set_item_px(&mut buf, 54, x, y, [172, 172, 180, 255]);
            set_item_px(&mut buf, 54, x - 1, y, [128, 128, 136, 255]);
            if x >= 1 {
                set_item_px(&mut buf, 54, x, y + 1, [104, 104, 112, 255]);
            }
        }
        // Mango (arriba-derecha).
        for y in 1..4u16 {
            set_item_px(&mut buf, 54, 13, y, [150, 150, 158, 255]);
            set_item_px(&mut buf, 54, 14, y, [110, 110, 118, 255]);
        }
        // Chispa en el punto de impacto (naranja, detalle de legibilidad).
        set_item_px(&mut buf, 54, 6, 9, [250, 172, 32, 255]);
        set_item_px(&mut buf, 54, 7, 8, [255, 236, 112, 255]);
    }

    // 55 Glowstone Dust (Fase 13C; wiki Glowstone (Dust)): montoncito
    // irregular de polvo dorado con motas brillantes (recreación
    // original; mismo lenguaje que el polvo de redstone).
    {
        let mut rng = Rng::new(556);
        for y in 6..13u16 {
            for x in 3..13u16 {
                // Montón ovalado con borde ruidoso.
                let dx = x as i32 - 8;
                let dy = (y as i32 - 9) * 2;
                let r2 = dx * dx + dy * dy;
                let edge = 26 + rng.range(-5, 5);
                if r2 <= edge {
                    let v = rng.range(0, 3);
                    let c = if v == 0 {
                        [255, 232, 128, 255]
                    } else if v == 1 {
                        [228, 178, 62, 255]
                    } else {
                        [186, 138, 44, 255]
                    };
                    set_item_px(&mut buf, 55, x, y, c);
                }
            }
        }
        // Polvo suelto alrededor.
        set_item_px(&mut buf, 55, 2, 12, [228, 178, 62, 255]);
        set_item_px(&mut buf, 55, 13, 12, [186, 138, 44, 255]);
        set_item_px(&mut buf, 55, 8, 13, [228, 178, 62, 255]);
    }

    // 56 Ghast Tear (Fase 13D; wiki Ghast): gota pálida con punta
    // arriba y brillo (recreación original; el drop es 0-1 Lágrima de
    // Ghast al morir).
    {
        for y in 0..TILE as i32 {
            for x in 0..TILE as i32 {
                // Punta estrecha arriba + bulbo ovalado abajo.
                let tip = y >= 2 && y <= 7 && (x - 8).abs() * 3 <= (y - 2);
                let bulb = (x - 8) * (x - 8) + (y - 9) * (y - 9) <= 16;
                if tip || bulb {
                    let c = if x <= 7 && y <= 8 {
                        [250, 244, 248, 255] // cara iluminada
                    } else if x >= 9 || y >= 11 {
                        [198, 180, 194, 255] // sombra
                    } else {
                        [234, 222, 232, 255]
                    };
                    set_item_px(&mut buf, 56, x as u16, y as u16, c);
                }
            }
        }
        set_item_px(&mut buf, 56, 6, 8, [255, 255, 255, 255]);
    }

    // 57 Blaze Rod (Fase 13D; wiki Blaze): vara naranja-amarilla en
    // diagonal (recreación original; drop 0-1 del Blaze).
    for t in 0..10i32 {
        let x = 3 + t;
        let y = 12 - t;
        let hi = t < 3 || t > 7; // extremos más apagados
        let c_main = if hi { [214, 140, 36, 255] } else { [248, 176, 52, 255] };
        set_item_px(&mut buf, 57, x as u16, y as u16, c_main);
        set_item_px(&mut buf, 57, (x + 1) as u16, y as u16, [196, 118, 26, 255]);
        set_item_px(&mut buf, 57, x as u16, (y + 1) as u16, [255, 208, 96, 255]);
        set_item_px(&mut buf, 57, (x + 1) as u16, (y + 1) as u16, [196, 118, 26, 255]);
    }

    // 58 Gold Nugget (Fase 13D; wiki Gold Nugget): pepita dorada
    // irregular (recreación original; drop 0-1 del Zombie Pigman).
    {
        let mut rng = Rng::new(558);
        for y in 0..TILE as i32 {
            for x in 0..TILE as i32 {
                let d2 = (x - 8) * (x - 8) + (y - 9) * (y - 9);
                let edge = 20 + rng.range(-3, 3);
                if d2 <= edge {
                    let c = if x + y <= 15 {
                        [252, 226, 96, 255] // cara iluminada
                    } else if x + y >= 21 {
                        [204, 164, 48, 255] // sombra
                    } else {
                        [238, 196, 66, 255]
                    };
                    set_item_px(&mut buf, 58, x as u16, y as u16, c);
                }
            }
        }
        set_item_px(&mut buf, 58, 6, 7, [255, 244, 170, 255]);
    }

    // -- 59 Ender Pearl (Fase 14A; wiki Ender Pearl): esfera
    //    verde-azulada con brillo superior-izquierdo. --
    {
        for y in 0..TILE as i32 {
            for x in 0..TILE as i32 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r2 = dx * dx + dy * dy;
                if r2 <= 27.0 {
                    let mut c = [24, 92, 82, 255u8];
                    if dx < -1.0 && dy < -1.0 {
                        c = [96, 190, 170, 255];
                    }
                    if r2 >= 20.0 {
                        c = [12, 56, 50, 255];
                    }
                    set_item_px(&mut buf, 59, x as u16, y as u16, c);
                }
            }
        }
        set_item_px(&mut buf, 59, 5, 5, [170, 235, 220, 255]);
        set_item_px(&mut buf, 59, 6, 5, [170, 235, 220, 255]);
    }

    // -- 60 Blaze Powder (Fase 14A; wiki Blaze Powder): montículo de
    //    polvo naranja-amarillo que ensancha hacia abajo, con granos
    //    sueltos y brillos. --
    {
        let mut rng = Rng::new(560);
        for y in 7..15u16 {
            let spread = (y - 7) as i32;
            let x0 = (7 - spread).max(1) as u16;
            let x1 = (8 + spread).min(14) as u16;
            for x in x0..=x1 {
                let v = rng.range(0, 40);
                let c = [
                    clamp255(230 + v),
                    clamp255(140 + v / 2),
                    clamp255(30 + v / 4),
                    255,
                ];
                set_item_px(&mut buf, 60, x, y, c);
            }
        }
        // Granos sueltos sobre el montículo.
        for &(x, y) in &[(6, 5), (9, 4), (7, 3), (10, 6)] {
            set_item_px(&mut buf, 60, x, y, [255, 190, 70, 255]);
        }
        // Brillos.
        for &(x, y) in &[(6, 9), (9, 11)] {
            set_item_px(&mut buf, 60, x, y, [255, 225, 130, 255]);
        }
    }

    // -- 61 Eye of Ender (Fase 14A; wiki Eye of Ender): orbe
    //    verde-azulado con pupila vertical oscura y brillo. --
    {
        for y in 0..TILE as i32 {
            for x in 0..TILE as i32 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 8.5;
                let r2 = dx * dx + dy * dy;
                if r2 <= 30.0 {
                    let mut c = [58, 150, 130, 255u8];
                    if dx < -1.5 && dy < -1.5 {
                        c = [110, 205, 180, 255];
                    }
                    if r2 >= 23.0 {
                        c = [30, 96, 84, 255];
                    }
                    // Pupila: elipse vertical oscura.
                    if dx.abs() <= 1.6 && dy.abs() <= 3.4 {
                        c = [14, 36, 42, 255];
                    }
                    set_item_px(&mut buf, 61, x as u16, y as u16, c);
                }
            }
        }
        set_item_px(&mut buf, 61, 5, 6, [220, 250, 240, 255]);
    }

    // --- Fase 15A (ROADMAP 15A §3): iconos 62-65 ---

    //    62 Lapis Lazuli (wiki Lapis Lazuli: fragmentos azules
    //    irregulares — como el carbón pero de tinte azul). --
    {
        let mut rng = Rng::new(562);
        for y in 0..TILE {
            for x in 0..TILE {
                let r2 = d2(x as i32, y as i32);
                let edge = 26 + rng.range(-4, 4);
                if r2 <= edge {
                    let v = rng.range(0, 40);
                    set_item_px(
                        &mut buf,
                        62,
                        x,
                        y,
                        [
                            clamp255(30 + v / 2),
                            clamp255(64 + v),
                            clamp255(150 + v),
                            255,
                        ],
                    );
                }
            }
        }
        // Brillos azul claro.
        for &(x, y) in &[(5, 5), (6, 5), (9, 8)] {
            set_item_px(&mut buf, 62, x, y, [110, 160, 235, 255]);
        }
    }

    //    63 Paper (wiki Paper: hoja blanca con esquina doblada). --
    {
        for y in 2..14 {
            for x in 3..13 {
                // Esquina superior-derecha doblada.
                if x >= 10 && y <= 4 && (x - 10) + (4 - y) <= 2 {
                    continue;
                }
                let mut c = [236, 236, 226, 255u8];
                // Líneas de texto tenues.
                if (y == 6 || y == 8 || y == 10) && x >= 5 && x <= 10 {
                    c = [196, 196, 188, 255];
                }
                // Borde derecho/base más oscuro (volumen).
                if x == 12 || y == 13 {
                    c = [206, 206, 196, 255];
                }
                set_item_px(&mut buf, 63, x, y, c);
            }
        }
        // Esquina doblada (sombreada).
        for dy in 0..3 {
            for dx in 0..(3 - dy) {
                set_item_px(&mut buf, 63, (10 + dx) as u16, (4 + dy) as u16, [178, 178, 170, 255]);
            }
        }
    }

    //    64 Book (wiki Book 2011: libro cerrado — tapa + canto de
    //    páginas). --
    {
        // Cuerpo del libro (tapa roja-marrón).
        for y in 3..13 {
            for x in 3..13 {
                let mut c = [144, 62, 52, 255u8];
                if x == 3 || x == 4 {
                    c = [96, 40, 34, 255]; // lomo
                }
                if y == 3 || y == 12 {
                    c = [110, 48, 40, 255]; // sombras tapa
                }
                set_item_px(&mut buf, 64, x, y, c);
            }
        }
        // Canto de páginas (derecha e inferior: blanco crema).
        for y in 4..12 {
            set_item_px(&mut buf, 64, 13, y, [228, 222, 200, 255]);
        }
        for x in 4..13 {
            set_item_px(&mut buf, 64, x, 13, [206, 200, 180, 255]);
        }
        // Detalle dorado en la tapa.
        set_item_px(&mut buf, 64, 7, 6, [212, 176, 76, 255]);
        set_item_px(&mut buf, 64, 8, 7, [212, 176, 76, 255]);
        set_item_px(&mut buf, 64, 7, 8, [212, 176, 76, 255]);
    }

    //    65 Sugar (wiki Sugar: montoncito de cristales blancos). --
    {
        // Montículo blanco central.
        for y in 6..12 {
            let spread = (y - 5).max(1);
            let x0 = (8 - spread).max(2);
            let x1 = (8 + spread).min(13);
            for x in x0..=x1 {
                let v = {
                    let mut rng = Rng::new(565 + (x * 31 + y * 7) as u64);
                    rng.range(0, 36)
                };
                set_item_px(&mut buf, 65, x, y, [clamp255(226 + v / 3), clamp255(226 + v / 3), clamp255(220 + v / 4), 255]);
            }
        }
        // Cristales sueltos + brillos.
        for &(x, y) in &[(4, 8), (12, 9), (6, 5), (10, 5), (8, 4)] {
            set_item_px(&mut buf, 65, x, y, [246, 246, 240, 255]);
        }
        for &(x, y) in &[(7, 8), (9, 10)] {
            set_item_px(&mut buf, 65, x, y, [255, 255, 255, 255]);
        }
    }

    // ------------------------------------------------------------------
    // Fase 15B (wiki Glass Bottle / Potion / Brewing / Spider Eye):
    // botella de cristal + 17 bebidas. Recreaciones pixel-art
    // ORIGINALES: silueta de botella (cuello + cuerpo) con líquido de
    // color propio de cada familia (interpretación documentada en el
    // ROADMAP 15B — la wiki 2011 no define los colores de los íconos).
    // ------------------------------------------------------------------

    // -- 66 Glass Bottle / 67 Water Bottle / 69..83 pociones: la misma
    //    silueta; `liquid` = None (vacía) o color RGB del líquido. --
    fn draw_bottle_icon(buf: &mut [u8], icon: usize, liquid: Option<[u8; 3]>) {
        let glass = [198u8, 216u8, 234u8]; // contorno
        let glass_in = [168u8, 194u8, 218u8]; // interior vítreo
        let shine = [240u8, 248u8, 255u8];
        // Label de la fila en que empieza el líquido (7 = cuerpo medio).
        let liq_top = 7u16;
        // Borde horizontal del cuerpo por fila (esquinas redondeadas).
        let body_span = |y: u16| -> Option<(u16, u16)> {
            match y {
                5 => Some((4, 11)),
                6..=13 => Some((3, 12)),
                14 => Some((4, 11)),
                _ => None,
            }
        };
        for y in 0..TILE {
            // Cuello (filas 1-4).
            if (1..=4).contains(&y) {
                let (x0, x1) = if y == 1 { (5, 10) } else { (6, 9) };
                for x in x0..=x1 {
                    let edge = x == x0 || x == x1 || y == 1;
                    if edge {
                        set_item_px(buf, icon, x, y, [glass[0], glass[1], glass[2], 255]);
                    } else {
                        set_item_px(buf, icon, x, y, [glass_in[0], glass_in[1], glass_in[2], 120]);
                    }
                }
            }
            // Cuerpo (filas 5-14).
            if let Some((x0, x1)) = body_span(y) {
                for x in x0..=x1 {
                    if (y == 6 || y == 13) && (x == x0 || x == x1) {
                        continue; // esquinas redondeadas (transparentes)
                    }
                    let edge = x == x0 || x == x1 || y == 14;
                    let in_liquid = liquid.is_some() && y >= liq_top && !edge;
                    if in_liquid {
                        let c = liquid.unwrap();
                        set_item_px(buf, icon, x, y, [c[0], c[1], c[2], 255]);
                    } else if edge {
                        set_item_px(buf, icon, x, y, [glass[0], glass[1], glass[2], 255]);
                    } else {
                        set_item_px(buf, icon, x, y, [glass_in[0], glass_in[1], glass_in[2], 120]);
                    }
                }
            }
        }
        // Brillo vertical en el costado izquierdo del cuerpo.
        for y in 8..13u16 {
            set_item_px(buf, icon, 4, y, [shine[0], shine[1], shine[2], 190]);
        }
        // Superficie del líquido (línea más clara).
        if liquid.is_some() {
            for x in 4..12u16 {
                let c = liquid.unwrap();
                set_item_px(
                    buf,
                    icon,
                    x,
                    liq_top,
                    [
                        clamp255(c[0] as i32 + 40),
                        clamp255(c[1] as i32 + 40),
                        clamp255(c[2] as i32 + 40),
                        255,
                    ],
                );
            }
        }
    }

    draw_bottle_icon(&mut buf, 66, None); // Glass Bottle (vacía)
    draw_bottle_icon(&mut buf, 67, Some([110, 168, 232])); // Water Bottle
    // Bases sin efecto (wiki Brewing: Primary).
    draw_bottle_icon(&mut buf, 69, Some([116, 108, 46])); // Awkward (oliva)
    draw_bottle_icon(&mut buf, 70, Some([128, 128, 128])); // Mundane (gris)
    draw_bottle_icon(&mut buf, 71, Some([166, 152, 118])); // Thick (beige)
    // Swiftness (familia amarilla; II más anaranjada).
    draw_bottle_icon(&mut buf, 72, Some([232, 222, 92]));
    draw_bottle_icon(&mut buf, 73, Some([206, 188, 58]));
    draw_bottle_icon(&mut buf, 74, Some([240, 176, 40]));
    // Poison (familia verde).
    draw_bottle_icon(&mut buf, 75, Some([86, 182, 62]));
    draw_bottle_icon(&mut buf, 76, Some([52, 150, 42]));
    draw_bottle_icon(&mut buf, 77, Some([32, 118, 34]));
    // Regeneration (familia rosa).
    draw_bottle_icon(&mut buf, 78, Some([222, 102, 162]));
    draw_bottle_icon(&mut buf, 79, Some([198, 72, 130]));
    draw_bottle_icon(&mut buf, 80, Some([238, 62, 178]));
    // Strength (familia roja).
    draw_bottle_icon(&mut buf, 81, Some([198, 52, 42]));
    draw_bottle_icon(&mut buf, 82, Some([166, 32, 32]));
    draw_bottle_icon(&mut buf, 83, Some([138, 22, 24]));

    // -- 84..98 Splash potions (Fase 15C; wiki Splash Potion: "Their
    //    flask has a different shape than the original, resembling
    //    more of a Retort-type flask"): mismo cuerpo que la bebible
    //    pero cuello de DOBLE aro (retort) + gotas del líquido salpicando
    //    alrededor — recreación ORIGINAL procedural. --
    fn draw_splash_icon(buf: &mut [u8], icon: usize, liquid: [u8; 3]) {
        let glass = [198u8, 216u8, 234u8];
        let glass_in = [168u8, 194u8, 218u8];
        let shine = [240u8, 248u8, 255u8];
        let liq_top = 7u16;
        let body_span = |y: u16| -> Option<(u16, u16)> {
            match y {
                5 => Some((4, 11)),
                6..=13 => Some((3, 12)),
                14 => Some((4, 11)),
                _ => None,
            }
        };
        for y in 0..TILE {
            // Cuello retort: aro superior ancho (fila 1), segundo aro
            // (fila 2) y cuello estrecho (filas 3-4).
            if (1..=4).contains(&y) {
                let (x0, x1) = match y {
                    1 => (4, 11),
                    2 => (5, 10),
                    _ => (6, 9),
                };
                for x in x0..=x1 {
                    let edge = x == x0 || x == x1 || y == 1;
                    if edge {
                        set_item_px(buf, icon, x, y, [glass[0], glass[1], glass[2], 255]);
                    } else {
                        set_item_px(buf, icon, x, y, [glass_in[0], glass_in[1], glass_in[2], 120]);
                    }
                }
            }
            // Cuerpo (idéntico a la silueta bebible).
            if let Some((x0, x1)) = body_span(y) {
                for x in x0..=x1 {
                    if (y == 6 || y == 13) && (x == x0 || x == x1) {
                        continue; // esquinas redondeadas (transparentes)
                    }
                    let edge = x == x0 || x == x1 || y == 14;
                    let in_liquid = y >= liq_top && !edge;
                    if in_liquid {
                        set_item_px(buf, icon, x, y, [liquid[0], liquid[1], liquid[2], 255]);
                    } else if edge {
                        set_item_px(buf, icon, x, y, [glass[0], glass[1], glass[2], 255]);
                    } else {
                        set_item_px(buf, icon, x, y, [glass_in[0], glass_in[1], glass_in[2], 120]);
                    }
                }
            }
        }
        // Brillo vertical en el costado izquierdo del cuerpo.
        for y in 8..13u16 {
            set_item_px(buf, icon, 4, y, [shine[0], shine[1], shine[2], 190]);
        }
        // Superficie del líquido (línea más clara).
        for x in 4..12u16 {
            set_item_px(
                buf,
                icon,
                x,
                liq_top,
                [
                    clamp255(liquid[0] as i32 + 40),
                    clamp255(liquid[1] as i32 + 40),
                    clamp255(liquid[2] as i32 + 40),
                    255,
                ],
            );
        }
        // Gotas del líquido salpicando alrededor del frasco (en zonas
        // transparentes del tile; originales).
        for &(x, y) in &[(1u16, 3u16), (14, 5), (2, 12), (13, 14)] {
            set_item_px(buf, icon, x, y, [liquid[0], liquid[1], liquid[2], 255]);
        }
    }

    draw_splash_icon(&mut buf, 84, [116, 108, 46]); // Splash Awkward (oliva)
    draw_splash_icon(&mut buf, 85, [128, 128, 128]); // Splash Mundane (gris)
    draw_splash_icon(&mut buf, 86, [166, 152, 118]); // Splash Thick (beige)
    // Swiftness (familia amarilla; II más anaranjada).
    draw_splash_icon(&mut buf, 87, [232, 222, 92]);
    draw_splash_icon(&mut buf, 88, [206, 188, 58]);
    draw_splash_icon(&mut buf, 89, [240, 176, 40]);
    // Poison (familia verde).
    draw_splash_icon(&mut buf, 90, [86, 182, 62]);
    draw_splash_icon(&mut buf, 91, [52, 150, 42]);
    draw_splash_icon(&mut buf, 92, [32, 118, 34]);
    // Regeneration (familia rosa).
    draw_splash_icon(&mut buf, 93, [222, 102, 162]);
    draw_splash_icon(&mut buf, 94, [198, 72, 130]);
    draw_splash_icon(&mut buf, 95, [238, 62, 178]);
    // Strength (familia roja).
    draw_splash_icon(&mut buf, 96, [198, 52, 42]);
    draw_splash_icon(&mut buf, 97, [166, 32, 32]);
    draw_splash_icon(&mut buf, 98, [138, 22, 24]);

    //    99 Bow (Fase 16A; wiki Bow 2011): arco curvo de madera con
    //    cuerda tensa vertical conectando las dos puntas — recreación
    //    ORIGINAL procedural (rejilla 4x25 llena: última celda). --
    {
        let wood = [150u8, 96u8, 48u8, 255u8];
        let wood_dark = [104u8, 64u8, 28u8, 255u8];
        let grip = [88u8, 54u8, 24u8, 255u8];
        let string_c = [232u8, 232u8, 222u8, 255u8];
        // Cuerda vertical (x=11, de punta a punta del arco).
        for y in 2..=13u16 {
            set_item_px(&mut buf, 99, 11, y, string_c);
        }
        // Brazo curvo (parábola: vértice central en x=6, puntas en
        // x=9-10 tocando la cuerda).
        for &(y, x0, x1) in &[
            (2u16, 9u16, 10u16),
            (3, 8, 8),
            (4, 7, 7),
            (5, 6, 6),
            (6, 6, 6),
            (7, 6, 6),
            (8, 6, 6),
            (9, 6, 6),
            (10, 6, 6),
            (11, 7, 7),
            (12, 8, 8),
            (13, 9, 10),
        ] {
            for x in x0..=x1 {
                let c = if (7..=8).contains(&y) {
                    grip // empúñadura central
                } else if x == x0 {
                    wood_dark // sombra del borde izquierdo
                } else {
                    wood
                };
                set_item_px(&mut buf, 99, x, y, c);
            }
        }
    }

    //    100..115 Armaduras (Fase 16B; wiki Armor/Durability/Leather/
    //    Iron Ingot 2011): 4 formas ORIGINALES (yelmo/cap, pechera/
    //    tunic, pildoras/pants, botas) × 4 materiales (cuero, hierro,
    //    oro, diamante) — pixel-art procedural con sombreado (fila alta
    //    clara, fila baja oscura). --
    fn draw_armor_icon(
        buf: &mut [u8],
        icon: usize,
        piece: u8,
        base: [u8; 3],
        light: [u8; 3],
        dark: [u8; 3],
    ) {
        match piece {
            0 => {
                // Yelmo/cap: cúpula + solapas laterales, cara abierta.
                for y in 2u16..=8 {
                    let (x0, x1) = if y == 2 {
                        (5, 10)
                    } else if y == 3 {
                        (4, 11)
                    } else {
                        (3, 12)
                    };
                    let col =
                        if y == 2 { light } else if y == 8 { dark } else { base };
                    for x in x0..=x1 {
                        set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                    }
                }
                for y in 9u16..=12 {
                    let col =
                        if y == 9 { light } else if y == 12 { dark } else { base };
                    for &(x0, x1) in &[(3u16, 4u16), (11, 12)] {
                        for x in x0..=x1 {
                            set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                        }
                    }
                }
            }
            1 => {
                // Pechera/tunic: barra de hombros + torso.
                for y in 2u16..=4 {
                    let col = if y == 2 { light } else if y == 4 { dark } else { base };
                    for x in 2u16..=13 {
                        set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                    }
                }
                for y in 5u16..=13 {
                    let col = if y == 5 { light } else if y == 13 { dark } else { base };
                    for x in 4u16..=11 {
                        set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                    }
                }
            }
            2 => {
                // Pildoras/pants: cinturilla + dos piernas.
                for y in 2u16..=5 {
                    let col = if y == 2 { light } else if y == 5 { dark } else { base };
                    for x in 3u16..=12 {
                        set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                    }
                }
                for y in 6u16..=13 {
                    let col = if y == 6 { light } else if y == 13 { dark } else { base };
                    for &(x0, x1) in &[(3u16, 6u16), (9, 12)] {
                        for x in x0..=x1 {
                            set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                        }
                    }
                }
            }
            _ => {
                // Botas: dos cañas + dos pies (puntas hacia fuera).
                for y in 5u16..=10 {
                    let col = if y == 5 { light } else if y == 10 { dark } else { base };
                    for &(x0, x1) in &[(2u16, 5u16), (10, 13)] {
                        for x in x0..=x1 {
                            set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                        }
                    }
                }
                for y in 11u16..=13 {
                    let col = if y == 11 { light } else { dark };
                    for &(x0, x1) in &[(1u16, 6u16), (9, 14)] {
                        for x in x0..=x1 {
                            set_item_px(buf, icon, x, y, [col[0], col[1], col[2], 255]);
                        }
                    }
                }
            }
        }
    }
    {
        // Orden material-mayor: cuero 100-103, hierro 104-107, oro
        // 108-111, diamante 112-115; dentro de cada material las piezas
        // en orden yelmo/pechera/pildoras/botas (mismo orden que
        // ARMOR_ITEMS en items.rs).
        let mats: [([u8; 3], [u8; 3], [u8; 3]); 4] = [
            ([146, 90, 46], [178, 118, 66], [102, 60, 28]),      // cuero
            ([218, 218, 218], [244, 244, 244], [156, 156, 156]), // hierro
            ([250, 226, 66], [255, 246, 140], [188, 158, 28]),   // oro
            ([92, 218, 205], [152, 240, 232], [46, 156, 146]),   // diamante
        ];
        for (m, &(base, light, dark)) in mats.iter().enumerate() {
            for (p, piece) in [0u8, 1, 2, 3].into_iter().enumerate() {
                draw_armor_icon(&mut buf, 100 + m * 4 + p, piece, base, light, dark);
            }
        }
    }

    //    68 Spider Eye (wiki Spider: drop 0-1 por muerte de jugador):
    //    ojo rojo con pupila oscura y brillo — recreación ORIGINAL. --
    {
        for y in 3..14u16 {
            for x in 3..14u16 {
                let d = d2(x as i32, y as i32);
                if d <= 25 {
                    // Iris rojo con anillo oscuro exterior.
                    let c = if d >= 18 { [142, 26, 26, 255] } else { [192, 42, 40, 255] };
                    set_item_px(&mut buf, 68, x, y, c);
                }
            }
        }
        // Pupila oscura central + brillo.
        for y in 7..10u16 {
            for x in 7..10u16 {
                set_item_px(&mut buf, 68, x, y, [40, 8, 8, 255]);
            }
        }
        set_item_px(&mut buf, 68, 5, 5, [255, 235, 235, 255]);
        set_item_px(&mut buf, 68, 6, 5, [255, 235, 235, 255]);
    }

    // --- Fase 16C: iconos 116-123 (Poción de Curación, splash,
    // Glistering Melon, Bowl, estofado, rodaja de melón, semillas y
    // Bone Meal). Recreaciones pixel-art ORIGINALES. --

    //    Helper: rodaja de melón (cuña circular: pulpa rosada, corteza
    //    verde y semillas) — la comparten el icono 121 (Melon Slice) y
    //    el 118 (Glistering Melon = rodaja + destellos dorados; wiki
    //    Melon_Slice_2011: la rejilla del ítem es una rodaja).
    fn draw_melon_slice_icon(buf: &mut [u8], icon: usize, glistering: bool) {
        let flesh = [226u8, 102u8, 102u8];
        let rind = [96u8, 152u8, 52u8];
        let seed = [44u8, 32u8, 20u8];
        for y in 2..14u16 {
            for x in 2..14u16 {
                let dx = x as i32 - 7;
                let dy = y as i32 - 8;
                let d2 = dx * dx + dy * dy;
                if d2 > 27 {
                    continue;
                }
                let c = if d2 > 16 { rind } else { flesh };
                set_item_px(buf, icon, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Semillas oscuras.
        for &(sx, sy) in &[(6u16, 7u16), (9, 9), (7, 11)] {
            set_item_px(buf, icon, sx, sy, [seed[0], seed[1], seed[2], 255]);
        }
        if glistering {
            // Destellos dorados (Glistering Melon = rodaja + oro; la
            // wiki 2011 no trae sprite propio — recreación original).
            for &(gx, gy) in &[(3u16, 4u16), (12, 5), (4, 12), (11, 12)] {
                set_item_px(buf, icon, gx, gy, [250, 226, 66, 255]);
            }
            set_item_px(buf, icon, 8, 5, [255, 246, 140, 255]);
        }
    }

    //    Helper: bowl de madera (lo comparten 119 y 120): borde claro
    //    + cuerpo cónico. Wiki Bowl_2011: 3 tablillas en V → 4 bowls.
    fn draw_bowl_icon(buf: &mut [u8], icon: usize) {
        let base = [146u8, 110u8, 66u8];
        let rim = [182u8, 142u8, 92u8];
        let dark = [104u8, 76u8, 44u8];
        // Borde (fila 7).
        for x in 2..14u16 {
            set_item_px(buf, icon, x, 7, [rim[0], rim[1], rim[2], 255]);
        }
        // Cuerpo cónico (filas 8-11).
        let spans = [(3u16, 12u16), (4, 11), (5, 10), (6, 9)];
        for (y, &(x0, x1)) in (8..12u16).zip(spans.iter()) {
            for x in x0..=x1 {
                let c = if x == x0 || y == 11 { dark } else { base };
                set_item_px(buf, icon, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Fondo (fila 12).
        for x in 6..10u16 {
            set_item_px(buf, icon, x, 12, [dark[0], dark[1], dark[2], 255]);
        }
    }

    //    116/117: Poción de Curación + splash (wiki Brewing_2011:
    //    "Restores healthbar|6 per potion. Instant" — calibrado con
    //    Bow_2011: healthbar|N = N HP). Líquido rojo claro (color de
    //    aproximación documentada — sin datos de color 2011, como en
    //    15B). Reutilizan el dibujo de botella/retort de 15B/15C.
    draw_bottle_icon(&mut buf, 116, Some([226, 84, 84]));
    draw_splash_icon(&mut buf, 117, [226, 84, 84]);

    //    118: Glistering Melon (rodaja + destellos dorados).
    draw_melon_slice_icon(&mut buf, 118, true);

    //    119: Bowl vacío.
    draw_bowl_icon(&mut buf, 119);

    //    120: Mushroom Stew — el bowl con estofado marrón con motas
    //    de champiñón (rojo y marrón; wiki Mushroom_Stew_2011).
    {
        draw_bowl_icon(&mut buf, 120);
        let stew = [124u8, 84u8, 48u8];
        let stew_dark = [94u8, 62u8, 34u8];
        let red_spot = [178u8, 46u8, 42u8];
        let brown_spot = [140u8, 96u8, 54u8];
        // Montículo de estofado sobre el borde (filas 5-7).
        for y in 5..8u16 {
            let x0 = if y == 5 { 5 } else { 4 };
            let x1 = if y == 5 { 10 } else { 11 };
            for x in x0..=x1 {
                let c = if (x + y) % 3 == 0 { stew_dark } else { stew };
                set_item_px(&mut buf, 120, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Motas de champiñón.
        for &(sx, sy) in &[(5u16, 6u16), (8, 5), (10, 6)] {
            set_item_px(&mut buf, 120, sx, sy, [red_spot[0], red_spot[1], red_spot[2], 255]);
        }
        for &(sx, sy) in &[(6u16, 5u16), (9, 6), (7, 6)] {
            set_item_px(&mut buf, 120, sx, sy, [brown_spot[0], brown_spot[1], brown_spot[2], 255]);
        }
    }

    //    121: Melon Slice (rodaja sola).
    draw_melon_slice_icon(&mut buf, 121, false);

    //    122: Melon Seeds — semillas pálidas dispersas (wiki
    //    Melon_Seeds_2011: stack 64).
    {
        let seed_light = [198u8, 184u8, 124u8];
        let seed_dark = [142u8, 128u8, 78u8];
        for &(sx, sy) in &[(4u16, 4u16), (9, 3), (12, 6), (5, 9), (9, 11), (3, 7)] {
            set_item_px(&mut buf, 122, sx, sy, [seed_light[0], seed_light[1], seed_light[2], 255]);
            set_item_px(&mut buf, 122, sx + 1, sy, [seed_light[0], seed_light[1], seed_light[2], 255]);
            set_item_px(&mut buf, 122, sx, sy + 1, [seed_dark[0], seed_dark[1], seed_dark[2], 255]);
        }
    }

    //    123: Bone Meal — montículo de polvo hueso (wiki Bone_Meal
    //    2011: 1 hueso → 3; stack 64).
    {
        let powder = [234u8, 234u8, 226u8];
        let speck = [196u8, 196u8, 188u8];
        let bottom = [208u8, 208u8, 200u8];
        // Montículo irregular: el borde superior baja hacia los lados.
        for x in 3..13u16 {
            let top = if x >= 5 && x <= 10 { 8 } else if x == 4 || x == 11 { 9 } else { 10 };
            for y in top..14u16 {
                let c = if y == 13 {
                    bottom
                } else if (x * 7 + y * 3) % 5 == 0 {
                    speck
                } else {
                    powder
                };
                set_item_px(&mut buf, 123, x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }

    //    124: Slimeball — bola de gelatina verde (wiki Slimeball
    //    2011 rev 207740: stack 64, la suelta el Tiny slime 0-2).
    //    Recreación pixel-art ORIGINAL: blob verde con brillo claro
    //    arriba-izquierda, borde oscuro abajo y una gota colgando
    //    (viscosidad). No se copian assets de Mojang.
    {
        let base = [108u8, 190u8, 66u8];
        let light = [168u8, 232u8, 128u8];
        let dark = [64u8, 132u8, 40u8];
        // Blob: elipse ancha (centro ~8,8; rx 5.5, ry 4.5) con la
        // parte inferior más plana (gelatina apoyada).
        for y in 4..13u16 {
            let dy = y as f32 - 8.0;
            let span = (1.0 - (dy * dy) / 20.25).max(0.0).sqrt() * 5.5;
            let x0 = (8.0 - span).round().max(2.0) as u16;
            let x1 = (8.0 + span).round().min(13.0) as u16;
            for x in x0..=x1 {
                let dx = x as f32 - 8.0;
                let edge = (dx * dx) / 30.25 + (dy * dy) / 20.25 > 0.72;
                let c = if edge && y >= 9 {
                    dark
                } else if dx < -1.0 && dy < -1.0 {
                    light
                } else {
                    base
                };
                set_item_px(&mut buf, 124, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Gota viscosa colgando del borde inferior.
        set_item_px(&mut buf, 124, 8, 13, [dark[0], dark[1], dark[2], 255]);
        set_item_px(&mut buf, 124, 8, 14, [base[0], base[1], base[2], 255]);
    }

    //    125: Snowball — bola de nieve compacta (wiki Snowball 2011
    //    rev 207838: stack 16, arrojable; la sueltan las capas de
    //    nieve con pala y el Snow Block con pala ×4). Recreación
    //    pixel-art ORIGINAL: bola blanca con brillo arriba-
    //    izquierda, borde azulados abajo y dos motas de sombra. No
    //    se copian assets de Mojang.
    {
        let base = [242u8, 247u8, 253u8];
        let light = [255u8, 255u8, 255u8];
        let dark = [196u8, 212u8, 236u8];
        // Bola: círculo (centro ~8,8; radio 5) con el borde inferior
        // azuladow y brillo en el cuadrante superior-izquierdo.
        for y in 3..14u16 {
            let dy = y as f32 - 8.0;
            let span = (25.0 - dy * dy).max(0.0).sqrt();
            if span < 0.5 {
                continue;
            }
            let x0 = (8.0 - span).round().max(2.0) as u16;
            let x1 = (8.0 + span).round().min(13.0) as u16;
            for x in x0..=x1 {
                let dx = x as f32 - 8.0;
                let edge = dx * dx + dy * dy > 16.0;
                let c = if edge && dy > 1.0 {
                    dark
                } else if dx < -1.0 && dy < -1.0 {
                    light
                } else {
                    base
                };
                set_item_px(&mut buf, 125, x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Dos motas de sombra (volumen).
        set_item_px(&mut buf, 125, 6, 10, [dark[0], dark[1], dark[2], 255]);
        set_item_px(&mut buf, 125, 9, 11, [dark[0], dark[1], dark[2], 255]);
    }

    //    126..136: discos de música (wiki Music_Disc_2011 rev 194731).
    //    Recreación pixel-art ORIGINAL: vinilo negro con surcos
    //    concéntricos + etiqueta de color central + eje. El 13 = dorado
    //    y el cat = verde (wiki invimage «Gold Disc»/«Green Disc»);
    //    los otros 9 = colores distintivos (relleno documentado — la
    //    wiki 2011 no da los colores de etiqueta). No se copian assets
    //    de Mojang.
    {
        let disc_labels: [(usize, [u8; 3]); 11] = [
            (126, [230, 180, 40]),  // 13 — dorado.
            (127, [80, 180, 60]),   // cat — verde.
            (128, [70, 110, 220]),  // blocks — azul.
            (129, [210, 70, 60]),   // chirp — rojo.
            (130, [150, 80, 200]),  // far — púrpura.
            (131, [230, 130, 180]), // mall — rosa.
            (132, [230, 140, 50]),  // mellohi — naranja.
            (133, [60, 190, 180]),  // stal — turquesa.
            (134, [150, 100, 60]),  // strad — marrón.
            (135, [100, 100, 110]), // ward — gris oscuro.
            (136, [55, 55, 58]),    // 11 — negro (shattered).
        ];
        let vinyl = [30u8, 28u8, 32u8];
        let groove = [52u8, 50u8, 56u8];
        for &(icon, label) in disc_labels.iter() {
            for y in 0..TILE {
                for x in 0..TILE {
                    let dx = x as f32 - 8.0;
                    let dy = y as f32 - 8.0;
                    let d2 = dx * dx + dy * dy;
                    if d2 > 42.0 {
                        continue; // fuera del vinilo.
                    }
                    let mut c = vinyl;
                    // Surcos concéntricos.
                    if (d2 >= 30.0 && d2 <= 34.0) || (d2 >= 18.0 && d2 <= 21.0) {
                        c = groove;
                    }
                    // Etiqueta de color central.
                    if d2 <= 9.0 {
                        c = label;
                    }
                    // Eje central.
                    if d2 <= 1.5 {
                        c = [18, 16, 15];
                    }
                    // Brillo sutil arriba-izq del vinilo.
                    if d2 > 9.0 && dx < -1.5 && dy < -1.5 {
                        c = [
                            c[0].saturating_add(18),
                            c[1].saturating_add(18),
                            c[2].saturating_add(18),
                        ];
                    }
                    set_item_px(&mut buf, icon, x, y, [c[0], c[1], c[2], 255]);
                }
            }
        }
    }

    // --- Fase 18A (agricultura; ROADMAP 18A §2): 5 azadas (137..141)
    // + semillas de trigo (142). Recreaciones pixel-art ORIGINALES:
    // mango diagonal compartido (draw_tool_handle) + hoja de azada;
    // las semillas son granos tan diminutos (wiki Wheat_Seeds_2011:
    // «Seeds» — recreación original, sin sprite de Mojang). --
    {
        // Paletas por material (la de oro coincide con la del lingote).
        let palettes: [[u8; 4]; 5] = [
            [146, 110, 60, 255],  // madera (base)
            [125, 125, 125, 255], // piedra
            [216, 216, 216, 255], // hierro
            [250, 226, 66, 255],  // oro
            [96, 224, 224, 255],  // diamante
        ];
        let lights: [[u8; 4]; 5] = [
            [176, 138, 84, 255],
            [155, 155, 155, 255],
            [245, 245, 245, 255],
            [255, 246, 140, 255],
            [160, 244, 244, 255],
        ];
        let darks: [[u8; 4]; 5] = [
            [110, 82, 44, 255],
            [95, 95, 95, 255],
            [170, 170, 170, 255],
            [188, 158, 28, 255],
            [64, 190, 190, 255],
        ];
        for i in 0..5usize {
            let icon = 137 + i;
            draw_tool_handle(&mut buf, icon);
            draw_hoe_head(&mut buf, icon, palettes[i], lights[i], darks[i]);
        }
        // Semillas de trigo (142): 4 granos diminutos tan/ocre.
        let seed = [196u8, 164u8, 96u8, 255];
        let seed_dark = [156, 124, 60, 255];
        let seed_light = [224, 196, 128, 255];
        for &(sx, sy) in &[(4u16, 4u16), (9, 5), (5, 9), (10, 10)] {
            set_item_px(&mut buf, 142, sx, sy, seed_light);
            set_item_px(&mut buf, 142, sx + 1, sy, seed);
            set_item_px(&mut buf, 142, sx, sy + 1, seed);
            set_item_px(&mut buf, 142, sx + 1, sy + 1, seed_dark);
            set_item_px(&mut buf, 142, sx, sy + 2, seed_dark);
        }
    }

    // --- Fase 18B (leche y pastel; ROADMAP 18B §2): cubo de leche
    // (143) y pastel (144). Recreaciones pixel-art ORIGINALES: el cubo
    // reutiliza [`draw_bucket`] (Fase 11) con leche blanca; el pastel
    // es una rebanada vista en 3/4 — base marrón, glaseado blanco y
    // virutas rojas (wiki Cake_2011: «a brown base topped with white
    // frosting and red sprinkles»; Trivia: «in inventory looks
    // circular»). --
    {
        // Cubo de leche (143): cubo + leche blanca con brillos.
        draw_bucket(&mut buf, 143, Some([246, 242, 234, 255]));
        for &(x, y) in &[(5, 6), (9, 7)] {
            set_item_px(&mut buf, 143, x, y, [255, 255, 250, 255]);
        }
        // Pastel (144): cuerpo redondeado (esquinas recortadas) con
        // base marrón, glaseado blanco arriba y virutas rojas.
        let sponge = [178u8, 126, 82, 255];
        let sponge_dark = [148, 100, 62, 255];
        let frost = [240u8, 235, 228, 255];
        let sprinkle = [198u8, 42, 30, 255];
        for y in 4..13u16 {
            // Recorte de las esquinas (silueta redondeada).
            let x0 = if y == 4 || y == 12 { 3 } else { 2 };
            let x1 = if y == 4 || y == 12 { 12 } else { 13 };
            for x in x0..=x1 {
                let c = if y <= 6 {
                    frost
                } else if y == 12 {
                    sponge_dark
                } else {
                    sponge
                };
                set_item_px(&mut buf, 144, x, y, c);
            }
        }
        // Borde del glaseado (gotea 1 px sobre la esponja).
        for x in 3..13u16 {
            if x % 3 != 2 {
                set_item_px(&mut buf, 144, x, 7, frost);
            }
        }
        // Virutas rojas sobre el glaseado.
        for &(vx, vy) in &[(4u16, 5u16), (8, 4), (11, 5)] {
            set_item_px(&mut buf, 144, vx, vy, sprinkle);
        }
    }

    // --- Fase 18C (pesca; ROADMAP 18C §2): caña de pescar (145),
    // pescado crudo (146) y pescado cocido (147). Recreaciones
    // pixel-art ORIGINALES: la caña es un palo diagonal con línea y
    // boya rojo/blanco; los peces comparten silueta (cuerpo con aleta
    // dorsal, hoces a la izquierda, cola bifurcada a la derecha) en
    // paleta azul-grisácea cruda / dorada cocida. --
    {
        // Caña de pescar (145): palo diagonal de 2 px de ancho desde
        // (3,12) hasta la punta (12,3); línea clara colgando de la
        // punta; boya rojo arriba / blanco abajo al final de la línea.
        let wood = [146u8, 106, 56, 255];
        let wood_dark = [110, 78, 40, 255];
        let line = [222u8, 222, 226, 255];
        for i in 0..10u16 {
            let (x, y) = (3 + i, 12 - i);
            set_item_px(&mut buf, 145, x, y, wood);
            set_item_px(&mut buf, 145, x + 1, y, wood_dark);
        }
        // Línea: cae 1 px a la derecha de la punta y baja recta.
        set_item_px(&mut buf, 145, 13, 4, line);
        for y in 5..=8u16 {
            set_item_px(&mut buf, 145, 13, y, line);
        }
        // Boya (wiki Fishing_Rod_2011 describe el bobber; colores del
        // clon: rojo/blanco — dos cajas en el render 3D también).
        set_item_px(&mut buf, 145, 13, 9, [198u8, 42, 30, 255]);
        set_item_px(&mut buf, 145, 13, 10, [240u8, 240, 240, 255]);
        set_item_px(&mut buf, 145, 12, 10, [210u8, 210, 210, 255]);
        // Pescados (146 crudo / 147 cocido): silueta compartida.
        draw_fish(
            &mut buf,
            146,
            [106u8, 138, 168, 255],
            [150, 180, 205, 255],
            [70, 98, 128, 255],
            [188, 208, 222, 255],
        );
        draw_fish(
            &mut buf,
            147,
            [216u8, 146, 58, 255],
            [240, 186, 96, 255],
            [168, 102, 30, 255],
            [244, 206, 140, 255],
        );
        // Marcas de cocción del pescado dorado (puntos oscuros).
        for &(mx, my) in &[(6u16, 7u16), (9, 8), (7, 9)] {
            set_item_px(&mut buf, 147, mx, my, [140, 82, 24, 255]);
        }
    }

    // --- Fase 18D (silla; ROADMAP 18D §2): silla (148). Recreación
    // pixel-art ORIGINAL: asiento de cuero marrón con borlas (frenta
    // y trasera) más oscuras, costura clara al centro, cincha oscura
    // bajo el asiento y dos estribos colgando. --
    {
        let leather = [120u8, 75, 45, 255];
        let leather_dark = [82, 50, 28, 255];
        let stitch = [152, 102, 64, 255];
        let strap = [56, 34, 18, 255];
        // Asiento: filas y=6..9 con extremos recortados (elipse).
        for y in 6..=9u16 {
            let (x0, x1) = if y == 6 || y == 9 { (4, 11) } else { (3, 12) };
            for x in x0..=x1 {
                set_item_px(&mut buf, 148, x, y, leather);
            }
        }
        // Borlas: suben 2 px en los extremos (frenta izquierda /
        // trasera derecha) — silueta de silla.
        for y in 4..=5u16 {
            set_item_px(&mut buf, 148, 3, y, leather_dark);
            set_item_px(&mut buf, 148, 12, y, leather_dark);
        }
        // Costura clara al centro del asiento.
        for x in 5..=10u16 {
            set_item_px(&mut buf, 148, x, 7, stitch);
        }
        // Cincha: banda oscura bajo el asiento.
        for x in 4..=11u16 {
            set_item_px(&mut buf, 148, x, 10, strap);
        }
        // Estribos: dos anillas 2×2 colgando (y=11..12).
        for &sx in &[5u16, 9] {
            set_item_px(&mut buf, 148, sx, 11, strap);
            set_item_px(&mut buf, 148, sx + 1, 11, strap);
            set_item_px(&mut buf, 148, sx, 12, strap);
            set_item_px(&mut buf, 148, sx + 1, 12, strap);
        }
    }

    // --- Fase 19 (decoración; ROADMAP 19 §2): iconos 149-153.
    // Recreaciones pixel-art ORIGINALES: mini-calabaza con tallo,
    // mini jack-o-lantern con cara brillante, rosa, diente de León
    // y semillas verdes. --

    //    Pumpkin (149): calabaza naranja elíptica con costillas y
    //    tallo verde. --
    {
        let body = [216, 124, 32, 255];
        let groove = [176, 94, 22, 255];
        let light = [236, 146, 48, 255];
        let stem = [96, 108, 44, 255];
        // Cuerpo: filas 6..13, elipse (x 3..12).
        for y in 6..=13u16 {
            let (x0, x1) = if y == 6 || y == 13 { (5, 10) } else { (3, 12) };
            for x in x0..=x1 {
                let c = if x == 5 || x == 9 {
                    groove
                } else if x == 4 || x == 8 {
                    light
                } else {
                    body
                };
                set_item_px(&mut buf, 149, x, y, c);
            }
        }
        // Tallo: 2×2 encima.
        set_item_px(&mut buf, 149, 7, 4, stem);
        set_item_px(&mut buf, 149, 8, 4, stem);
        set_item_px(&mut buf, 149, 7, 5, [74, 88, 34, 255]);
        set_item_px(&mut buf, 149, 8, 5, [74, 88, 34, 255]);
    }

    //    Jack-O-Lantern (150): igual cuerpo + cara BRILLANTE
    //    (ojos 2×2 y boca con dientes en amarillo). --
    {
        // Cuerpo: mismo patrón que 149 pero más cálido.
        let body = [228, 134, 34, 255];
        let groove = [186, 102, 24, 255];
        for y in 6..=13u16 {
            let (x0, x1) = if y == 6 || y == 13 { (5, 10) } else { (3, 12) };
            for x in x0..=x1 {
                let c = if x == 5 || x == 9 { groove } else { body };
                set_item_px(&mut buf, 150, x, y, c);
            }
        }
        set_item_px(&mut buf, 150, 7, 4, [96, 108, 44, 255]);
        set_item_px(&mut buf, 150, 8, 4, [96, 108, 44, 255]);
        // Cara brillante.
        let glow = [255, 214, 74, 255];
        for &y in &[8u16, 9] {
            set_item_px(&mut buf, 150, 5, y, glow);
            set_item_px(&mut buf, 150, 6, y, glow);
            set_item_px(&mut buf, 150, 9, y, glow);
            set_item_px(&mut buf, 150, 10, y, glow);
        }
        for x in 5..=10u16 {
            if x != 7 && x != 8 {
                set_item_px(&mut buf, 150, x, 11, glow);
            }
        }
        set_item_px(&mut buf, 150, 7, 11, body);
        set_item_px(&mut buf, 150, 8, 11, body);
    }

    //    Rose (151) / Dandelion (152): mini-flor (pétalos + tallo)
    //    sobre fondo transparente — la rosa ROJA, el diente de
    //    León AMARILLO. --
    for &(icon, petal, petal_dark, center) in &[
        (151u16, [204, 42, 38, 255], [148, 24, 24, 255], [232, 196, 64, 255]),
        (152, [238, 206, 40, 255], [196, 158, 24, 255], [172, 128, 18, 255]),
    ] {
        // Tallo + hoja.
        for y in 9..14u16 {
            set_item_px(&mut buf, icon as usize, 7, y, [58, 122, 32, 255]);
        }
        set_item_px(&mut buf, icon as usize, 6, 11, [76, 148, 44, 255]);
        set_item_px(&mut buf, icon as usize, 8, 12, [76, 148, 44, 255]);
        // Cabeza: elipse radio ~3 en (7,5).
        for y in 2..9i32 {
            for x in 3..12i32 {
                let dx = x - 7;
                let dy = y - 5;
                let d2 = dx * dx + dy * dy;
                if d2 <= 9 {
                    let c = if d2 >= 7 { petal_dark } else { petal };
                    set_item_px(&mut buf, icon as usize, x as u16, y as u16, c);
                }
            }
        }
        set_item_px(&mut buf, icon as usize, 7, 5, center);
        set_item_px(&mut buf, icon as usize, 8, 5, center);
    }

    //    Pumpkin Seeds (153): 4 semillas verdes-aplanadas
    //    dispersas (gotas 2×1). --
    {
        let seed = [120, 158, 52, 255];
        let seed_dark = [86, 118, 34, 255];
        for &(sx, sy) in &[(4u16, 4u16), (9, 6), (5, 10), (10, 11)] {
            set_item_px(&mut buf, 153, sx, sy, seed);
            set_item_px(&mut buf, 153, sx + 1, sy, seed_dark);
        }
    }

    // -- Fase 20 (ROADMAP 20 §2) ------------------------------------

    //    Fence (154): mini-valla — 2 postes verticales + 2 travesaños
    //    horizontales, paleta de tablones de roble. --
    {
        let wood = [184, 148, 95, 255];
        let wood_dark = [139, 108, 65, 255];
        // Postes (x=4-5 y x=10-11, y=2..13).
        for y in 2..14u16 {
            for x in [4u16, 5u16, 10u16, 11u16] {
                let c = if x == 5 || x == 11 { wood_dark } else { wood };
                set_item_px(&mut buf, 154, x, y, c);
            }
        }
        // Travesaños (y=4-5 y y=9-10, x=2..13).
        for y in [4u16, 5u16, 9u16, 10u16] {
            for x in 2..14u16 {
                let c = if y == 5 || y == 10 { wood_dark } else { wood };
                set_item_px(&mut buf, 154, x, y, c);
            }
        }
    }

    //    Iron Bars (155): 3 barras verticales metálicas con huecos
    //    transparentes (mismo lenguaje que el tile 104: periodo 4 —
    //    barra de 3 px + hueco de 1 px). --
    {
        for y in 0..TILE {
            for x in 0..TILE {
                let slot = x % 4; // 0-2 barra; 3 hueco
                if slot == 3 {
                    continue; // transparente
                }
                let c = if slot == 0 {
                    [222, 222, 228, 255]
                } else if slot == 1 {
                    [178, 178, 186, 255]
                } else {
                    [128, 128, 138, 255]
                };
                set_item_px(&mut buf, 155, x, y, c);
            }
        }
    }

    //    Glass Pane (156): panel fino — marco claro + cristal
    //    semitransparente azulado + brillo diagonal (el vidrio del
    //    clon es semitransparente; el pipeline funde alfa). --
    {
        let frame = [214, 236, 244, 255];
        let glass = [170, 200, 220, 90];
        let shine = [235, 245, 250, 160];
        for y in 1..15u16 {
            for x in 1..15u16 {
                let border = x == 1 || x == 14 || y == 1 || y == 14;
                let c = if border { frame } else { glass };
                set_item_px(&mut buf, 156, x, y, c);
            }
        }
        // Brillo diagonal (dos segmentos).
        for k in 0..5u16 {
            set_item_px(&mut buf, 156, 4 + k, 10 - k, shine);
            set_item_px(&mut buf, 156, 9 + k, 13 - k, shine);
        }
    }

    //    Ladder (157): mini-escalera — 2 rieles verticales en los
    //    bordes (x=3-4 y x=11-12) + 4 travesaños horizontales, paleta
    //    de tablones de roble (mismo lenguaje que el tile 105 y el
    //    icono de valla 154). --
    {
        let wood = [184, 148, 95, 255];
        let wood_dark = [139, 108, 65, 255];
        // Rieles verticales (x=3-4 y x=11-12, y=1..14).
        for y in 1..15u16 {
            for x in [3u16, 4u16, 11u16, 12u16] {
                let c = if x == 4 || x == 12 { wood_dark } else { wood };
                set_item_px(&mut buf, 157, x, y, c);
            }
        }
        // Travesaños horizontales (y=2-3, 6-7, 10-11 y 13-14 no; usamos
        // 4 travesaños: y=2,3 / 6,7 / 10,11 y uno central y=13).
        for y in [2u16, 3u16, 6u16, 7u16, 10u16, 11u16, 13u16] {
            for x in 3..13u16 {
                let c = if y == 3 || y == 7 || y == 11 || y == 13 {
                    wood_dark
                } else {
                    wood
                };
                set_item_px(&mut buf, 157, x, y, c);
            }
        }
    }

    //    Trapdoor (158): mini-trampilla — panel cuadrado de tablones con
    //    MARCO de 2 px (la trampilla 2011 era roble + marco). Paleta
    //    de tablones de roble (mismo lenguaje que el tile 106). --
    {
        let wood = [184, 148, 95, 255];
        let wood_dark = [139, 108, 65, 255];
        for y in 2..14u16 {
            for x in 2..14u16 {
                let frame = x == 2 || x == 13 || y == 2 || y == 13;
                let seam = y == 7 || y == 8;
                let c = if frame {
                    wood_dark
                } else if seam {
                    [160, 126, 80, 255]
                } else {
                    wood
                };
                set_item_px(&mut buf, 158, x, y, c);
            }
        }
    }

    //    Fence Gate (159): mini-portón — DOS postes verticales (x=3-4 y
    //    x=11-12) + DOS travesaños horizontales (y=4-5 y y=10-11),
    //    paleta de tablones de roble (mismo lenguaje que el icono de
    //    valla 154 y el tile 107). --
    {
        let wood = [184, 148, 95, 255];
        let wood_dark = [139, 108, 65, 255];
        // Postes verticales.
        for y in 1..15u16 {
            for x in [3u16, 4u16, 11u16, 12u16] {
                let c = if x == 4 || x == 12 { wood_dark } else { wood };
                set_item_px(&mut buf, 159, x, y, c);
            }
        }
        // Travesaños horizontales (entre postes).
        for y in [4u16, 5u16, 10u16, 11u16] {
            for x in 3..13u16 {
                let c = if y == 5 || y == 11 { wood_dark } else { wood };
                set_item_px(&mut buf, 159, x, y, c);
            }
        }
    }

    //    Cactus (160): mini-cactus — columna verde con DOS brazos y
    //    espinas claras (mismo lenguaje verde que el tile 108). --
    {
        let green = [46, 138, 52, 255];
        let green_dark = [28, 104, 38, 255];
        let spine = [168, 208, 152, 255];
        // Columna central (x=6..9, y=1..14).
        for y in 1..14u16 {
            for x in 6..10u16 {
                let c = if x == 6 || x == 9 { green_dark } else { green };
                set_item_px(&mut buf, 160, x, y, c);
            }
        }
        // Brazo izquierdo (sube por x=3..4 desde y=5).
        for y in 5..10u16 {
            for x in 3..5u16 {
                let c = if x == 3 { green_dark } else { green };
                set_item_px(&mut buf, 160, x, y, c);
            }
        }
        for x in 4..7u16 {
            set_item_px(&mut buf, 160, x, 9, green);
            set_item_px(&mut buf, 160, x, 10, green_dark);
        }
        // Brazo derecho (sube por x=11..12 desde y=7).
        for y in 7..12u16 {
            for x in 11..13u16 {
                let c = if x == 12 { green_dark } else { green };
                set_item_px(&mut buf, 160, x, y, c);
            }
        }
        for x in 9..12u16 {
            set_item_px(&mut buf, 160, x, 11, green);
            set_item_px(&mut buf, 160, x, 12, green_dark);
        }
        // Espinas claras dispersas.
        for &(x, y) in &[(7, 3), (8, 6), (7, 9), (8, 12), (3, 6), (12, 8)] {
            set_item_px(&mut buf, 160, x, y, spine);
        }
    }

    //    Tintes (161-174): montoncito de POLVO del color de cada tinte
    //    (recreación pixel-art ORIGINAL — los ItemSprite 2011 de los
    //    tintes mezclados eran polvos de color). El ink sac (161) es
    //    una BOLSA oscura y las cocoa beans (164) tres GRanos marrones
    //    (son fuentes, no polvos). --
    draw_ink_sac(&mut buf, 161);
    draw_dye_pile(&mut buf, 162, [196, 40, 40]);    // Rose Red
    draw_dye_pile(&mut buf, 163, [64, 168, 64]);    // Cactus Green
    draw_cocoa_beans(&mut buf, 164);                // Cocoa Beans
    draw_dye_pile(&mut buf, 165, [136, 56, 168]);   // Purple Dye
    draw_dye_pile(&mut buf, 166, [40, 168, 176]);   // Cyan Dye
    draw_dye_pile(&mut buf, 167, [176, 176, 176]);  // Light Gray Dye
    draw_dye_pile(&mut buf, 168, [96, 96, 96]);     // Gray Dye
    draw_dye_pile(&mut buf, 169, [224, 136, 168]);  // Pink Dye
    draw_dye_pile(&mut buf, 170, [136, 208, 48]);   // Lime Dye
    draw_dye_pile(&mut buf, 171, [232, 200, 48]);   // Dandelion Yellow
    draw_dye_pile(&mut buf, 172, [96, 144, 224]);   // Light Blue Dye
    draw_dye_pile(&mut buf, 173, [192, 64, 176]);   // Magenta Dye
    draw_dye_pile(&mut buf, 174, [224, 128, 32]);   // Orange Dye

    //    Lanas de colores (175-189, Fase 22B): mini-swatch del color
    //    de cada lana (mismo RGB que su tile y que el tinte que la
    //    tiñe — wiki Wool_2011/Dye_2011). --
    draw_wool_icon(&mut buf, 175, [224, 128, 32], 5401); // Orange Wool
    draw_wool_icon(&mut buf, 176, [192, 64, 176], 5402); // Magenta Wool
    draw_wool_icon(&mut buf, 177, [96, 144, 224], 5403); // Light Blue Wool
    draw_wool_icon(&mut buf, 178, [232, 200, 48], 5404); // Yellow Wool
    draw_wool_icon(&mut buf, 179, [136, 208, 48], 5405); // Lime Wool
    draw_wool_icon(&mut buf, 180, [224, 136, 168], 5406); // Pink Wool
    draw_wool_icon(&mut buf, 181, [96, 96, 96], 5407); // Gray Wool
    draw_wool_icon(&mut buf, 182, [176, 176, 176], 5408); // Light Gray Wool
    draw_wool_icon(&mut buf, 183, [40, 168, 176], 5409); // Cyan Wool
    draw_wool_icon(&mut buf, 184, [136, 56, 168], 5410); // Purple Wool
    draw_wool_icon(&mut buf, 185, [38, 74, 168], 5411); // Blue Wool
    draw_wool_icon(&mut buf, 186, [124, 80, 44], 5412); // Brown Wool
    draw_wool_icon(&mut buf, 187, [64, 168, 64], 5413); // Green Wool
    draw_wool_icon(&mut buf, 188, [196, 40, 40], 5414); // Red Wool
    draw_wool_icon(&mut buf, 189, [34, 34, 42], 5415); // Black Wool

    // ------------------------------------------------------------------
    // Mejora 2 (17-dic-2026): iconos 190-207 — Fermented Spider Eye,
    // Magma Cream y las 16 pociones que faltan en 1.0. Recreaciones
    // pixel-art ORIGINALES (mismo lenguaje visual que las botellas 15B).
    // ------------------------------------------------------------------
    {
        // 190 Fermented Spider Eye: ojo/bola fermentada marrón-rojiza con
        // brillo y pupila oscura.
        for y in 2u16..=13 {
            for x in 2u16..=13 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                if dx * dx + dy * dy <= 26.0 {
                    let c = if (x as i32 - 7).abs() + (y as i32 - 7).abs() <= 3 {
                        [46, 22, 30, 255]
                    } else if dx < -1.0 && dy < -1.5 {
                        [176, 84, 88, 255]
                    } else if dx > 1.5 && dy > 1.5 {
                        [72, 26, 36, 255]
                    } else {
                        [124, 48, 62, 255]
                    };
                    set_item_px(&mut buf, 190, x, y, c);
                }
            }
        }
        set_item_px(&mut buf, 190, 5, 5, [236, 180, 176, 255]);
        set_item_px(&mut buf, 190, 6, 5, [236, 180, 176, 255]);
        // 191 Magma Cream: bola naranja con núcleo crema luminoso.
        for y in 2u16..=13 {
            for x in 2u16..=13 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r2 = dx * dx + dy * dy;
                if r2 <= 26.0 {
                    let c = if r2 <= 5.5 {
                        [252, 224, 130, 255]
                    } else if r2 <= 13.0 {
                        [244, 166, 54, 255]
                    } else if dx > 1.0 && dy > 1.0 {
                        [156, 66, 24, 255]
                    } else {
                        [224, 118, 34, 255]
                    };
                    set_item_px(&mut buf, 191, x, y, c);
                }
            }
        }
        set_item_px(&mut buf, 191, 5, 5, [255, 246, 196, 255]);
        set_item_px(&mut buf, 191, 6, 5, [255, 246, 196, 255]);
        // 192..199 pociones bebibles nuevas.
        draw_bottle_icon(&mut buf, 192, Some([232, 136, 48])); // Fire Resistance
        draw_bottle_icon(&mut buf, 193, Some([210, 108, 36])); // Fire Res. Ext
        draw_bottle_icon(&mut buf, 194, Some([132, 128, 104])); // Weakness
        draw_bottle_icon(&mut buf, 195, Some([110, 106, 84])); // Weakness Ext
        draw_bottle_icon(&mut buf, 196, Some([104, 100, 152])); // Slowness
        draw_bottle_icon(&mut buf, 197, Some([82, 78, 126])); // Slowness Ext
        draw_bottle_icon(&mut buf, 198, Some([128, 42, 136])); // Harming
        draw_bottle_icon(&mut buf, 199, Some([96, 28, 112])); // Harming II
        // 200..207 splash nuevas (retort + gotas, mismo esquema 15C).
        draw_splash_icon(&mut buf, 200, [232, 136, 48]);
        draw_splash_icon(&mut buf, 201, [210, 108, 36]);
        draw_splash_icon(&mut buf, 202, [132, 128, 104]);
        draw_splash_icon(&mut buf, 203, [110, 106, 84]);
        draw_splash_icon(&mut buf, 204, [104, 100, 152]);
        draw_splash_icon(&mut buf, 205, [82, 78, 126]);
        draw_splash_icon(&mut buf, 206, [128, 42, 136]);
        draw_splash_icon(&mut buf, 207, [96, 28, 112]);
    }

    // ------------------------------------------------------------------
    // Fase 23: iconos 208..225 — Clay, Brick, Cookie, Compass, Clock y las
    // formas de ítem de los bloques nuevos. Pixel-art ORIGINAL.
    // ------------------------------------------------------------------
    {
        // 208 Clay (bola): grumito gris-azulado.
        for y in 4u16..=12 {
            for x in 4u16..=12 {
                let dx = x as f32 - 8.0;
                let dy = y as f32 - 8.0;
                if dx * dx + dy * dy <= 18.0 {
                    let c = if dx < -1.0 && dy < -1.0 { [186, 194, 206, 255] } else if dx > 1.0 && dy > 1.0 { [122, 130, 146, 255] } else { [156, 164, 178, 255] };
                    set_item_px(&mut buf, 208, x, y, c);
                }
            }
        }
        // 209 Brick: ladrillo rojo con juntas.
        for y in 5u16..=11 {
            for x in 3u16..=12 {
                let mortar = y == 5 || y == 11 || x == 3 || x == 12;
                set_item_px(&mut buf, 209, x, y, if mortar { [196, 190, 176, 255] } else { [150, 72, 56, 255] });
            }
        }
        // 210 Cookie: galleta redonda marrón con pepitas de cacao.
        for y in 2u16..=13 {
            for x in 2u16..=13 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                if dx * dx + dy * dy <= 28.0 {
                    let c = if (x as i32 - 6).abs() + (y as i32 - 6).abs() <= 2 {
                        [74, 42, 24, 255]
                    } else if dx > 2.0 || dy > 2.0 {
                        [156, 100, 54, 255]
                    } else {
                        [194, 138, 76, 255]
                    };
                    set_item_px(&mut buf, 210, x, y, c);
                }
            }
        }
        // 211 Compass: disco gris con aguja roja.
        for y in 2u16..=13 {
            for x in 2u16..=13 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r2 = dx * dx + dy * dy;
                if r2 <= 28.0 {
                    let c = if r2 >= 18.0 { [96, 100, 108, 255] } else { [178, 184, 192, 255] };
                    set_item_px(&mut buf, 211, x, y, c);
                }
            }
        }
        for i in 0..5u16 {
            set_item_px(&mut buf, 211, 8 + i / 2, 7 - i, [204, 44, 40, 255]);
        }
        set_item_px(&mut buf, 211, 8, 8, [60, 60, 66, 255]);
        // 212 Clock: esfera dorada con sol arriba y luna abajo.
        for y in 2u16..=13 {
            for x in 2u16..=13 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r2 = dx * dx + dy * dy;
                if r2 <= 28.0 {
                    let c = if r2 >= 18.0 {
                        [148, 112, 40, 255]
                    } else if y < 8 {
                        [238, 208, 96, 255]
                    } else {
                        [54, 62, 98, 255]
                    };
                    set_item_px(&mut buf, 212, x, y, c);
                }
            }
        }
        set_item_px(&mut buf, 212, 7, 5, [255, 248, 196, 255]);
        set_item_px(&mut buf, 212, 8, 8, [60, 60, 66, 255]);
        set_item_px(&mut buf, 212, 9, 10, [214, 220, 240, 255]);
        // 213..225 formas de bloque: swatch con color y patrón simple.
        let fill = |buf: &mut [u8], icon: usize, x0: u16, y0: u16, x1: u16, y1: u16, c: [u8; 4]| {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    set_item_px(buf, icon, x, y, c);
                }
            }
        };
        // 213 Sandstone
        fill(&mut buf, 213, 2, 3, 13, 12, [216, 198, 148, 255]);
        for x in 2u16..=13 { set_item_px(&mut buf, 213, x, 3, [170, 152, 108, 255]); set_item_px(&mut buf, 213, x, 12, [170, 152, 108, 255]); }
        for y in [6u16, 9] { for x in 2u16..=13 { set_item_px(&mut buf, 213, x, y, [188, 168, 118, 255]); } }
        // 214 Sandstone Slab (media altura)
        fill(&mut buf, 214, 2, 8, 13, 12, [216, 198, 148, 255]);
        for x in 2u16..=13 { set_item_px(&mut buf, 214, x, 8, [170, 152, 108, 255]); set_item_px(&mut buf, 214, x, 12, [170, 152, 108, 255]); }
        // 215 Clay Block
        fill(&mut buf, 215, 2, 3, 13, 12, [158, 166, 178, 255]);
        for &(x, y) in &[(4u16, 5u16), (9, 7), (6, 10), (11, 4)] { set_item_px(&mut buf, 215, x, y, [132, 140, 154, 255]); }
        // 216 Bricks
        fill(&mut buf, 216, 2, 3, 13, 12, [150, 72, 56, 255]);
        for y in [3u16, 7, 8, 12] { for x in 2u16..=13 { set_item_px(&mut buf, 216, x, y, [196, 190, 176, 255]); } }
        for y in 4u16..=12 { for x in [2u16, 6, 10, 13] { set_item_px(&mut buf, 216, x, y, [196, 190, 176, 255]); } }
        // 217 Brick Stairs
        fill(&mut buf, 217, 2, 3, 13, 6, [150, 72, 56, 255]);
        fill(&mut buf, 217, 7, 7, 13, 12, [150, 72, 56, 255]);
        for x in 2u16..=13 { set_item_px(&mut buf, 217, x, 6, [196, 190, 176, 255]); }
        // 218 Brick Slab
        fill(&mut buf, 218, 2, 8, 13, 12, [150, 72, 56, 255]);
        for x in 2u16..=13 { set_item_px(&mut buf, 218, x, 8, [196, 190, 176, 255]); }
        // 219 Ice
        fill(&mut buf, 219, 2, 3, 13, 12, [150, 202, 232, 255]);
        for i in 0u16..8 { set_item_px(&mut buf, 219, 4 + i, 10 - i, [214, 240, 255, 255]); }
        // 220 Mycelium
        fill(&mut buf, 220, 2, 3, 13, 12, [134, 96, 67, 255]);
        fill(&mut buf, 220, 2, 3, 13, 5, [128, 110, 134, 255]);
        for &(x, y) in &[(5u16, 4u16), (9, 3), (11, 5)] { set_item_px(&mut buf, 220, x, y, [156, 136, 164, 255]); }
        // 221 Sponge
        fill(&mut buf, 221, 2, 3, 13, 12, [202, 188, 72, 255]);
        for &(x, y) in &[(4u16, 5u16), (8, 7), (11, 5), (6, 10), (10, 10)] { set_item_px(&mut buf, 221, x, y, [146, 132, 44, 255]); }
        // 222 Mossy Stone Brick
        fill(&mut buf, 222, 2, 3, 13, 12, [126, 126, 126, 255]);
        for y in [3u16, 7, 12] { for x in 2u16..=13 { set_item_px(&mut buf, 222, x, y, [76, 76, 76, 255]); } }
        for &(x, y) in &[(4u16, 5u16), (8, 9), (11, 5), (6, 10)] { set_item_px(&mut buf, 222, x, y, [72, 122, 58, 255]); }
        // 223 Cracked Stone Brick
        fill(&mut buf, 223, 2, 3, 13, 12, [126, 126, 126, 255]);
        for &(x, y) in &[(5u16, 4u16), (6, 5), (7, 6), (10, 9), (11, 10)] { set_item_px(&mut buf, 223, x, y, [52, 52, 52, 255]); }
        // 224 TNT
        fill(&mut buf, 224, 2, 3, 13, 12, [180, 44, 36, 255]);
        for y in 7u16..=9 { for x in 2u16..=13 { set_item_px(&mut buf, 224, x, y, [236, 232, 220, 255]); } }
        for x in [4u16, 7, 10] { set_item_px(&mut buf, 224, x, 8, [32, 24, 24, 255]); }
        // 225 Cauldron
        fill(&mut buf, 225, 2, 4, 13, 12, [62, 64, 70, 255]);
        fill(&mut buf, 225, 2, 4, 13, 5, [112, 116, 124, 255]);
        fill(&mut buf, 225, 4, 5, 11, 7, [34, 38, 46, 255]);
        for x in 2u16..=13 { set_item_px(&mut buf, 225, x, 12, [38, 40, 44, 255]); }
    }

    buf
}

/// Mini-swatch de LANA DE COLOR (Fase 22B): el patrón del tile de
/// lana teñido a escala de icono 16x16 (cuerpo de color + mechones
/// claros/sombra + esquinas redondeadas). `base` = RGB del color.
/// Recreación pixel-art ORIGINAL.
fn draw_wool_icon(buf: &mut [u8], icon: usize, base: [u8; 3], seed: u64) {
    let [r, g, b] = base;
    let base4 = [r, g, b, 255];
    let light = [
        r.saturating_add(30),
        g.saturating_add(30),
        b.saturating_add(30),
        255,
    ];
    let dark = [
        r.saturating_sub(36),
        g.saturating_sub(36),
        b.saturating_sub(36),
        255,
    ];
    // Cuerpo del swatch (x,y ∈ 2..=13).
    for y in 2..14u16 {
        for x in 2..14u16 {
            set_item_px(buf, icon, x, y, base4);
        }
    }
    // Mechones claros con sombra debajo (deterministic por semilla).
    let mut rng = Rng::new(seed);
    for _ in 0..10 {
        let x = rng.range(3, 12) as u16;
        let y = rng.range(3, 12) as u16;
        set_item_px(buf, icon, x, y, light);
        if x + 1 < 14 {
            set_item_px(buf, icon, x + 1, y, light);
        }
        if y + 1 < 14 {
            set_item_px(buf, icon, x, y + 1, dark);
        }
    }
    // Esquinas redondeadas (fondo transparente).
    for &(x, y) in &[(2, 2), (13, 2), (2, 13), (13, 13)] {
        set_item_px(buf, icon, x, y, [0, 0, 0, 0]);
    }
}

/// Montoncito de polvo de tinte (Fase 22A): colina trapezoidal con
/// borde inferior oscuro, cima clara y granos sueltos encima.
/// `base` = color RGB del tinte. Recreación pixel-art ORIGINAL.
fn draw_dye_pile(buf: &mut [u8], icon: usize, base: [u8; 3]) {
    let [r, g, b] = base;
    let base4 = [r, g, b, 255];
    let dark = [
        r.saturating_sub(48),
        g.saturating_sub(48),
        b.saturating_sub(48),
        255,
    ];
    let light = [
        (r as u16 + 48).min(255) as u8,
        (g as u16 + 48).min(255) as u8,
        (b as u16 + 48).min(255) as u8,
        255,
    ];
    // Colina: filas (y, x-inicio, x-fin).
    let rows: [(u16, u16, u16); 5] = [
        (9, 7, 8),
        (10, 6, 9),
        (11, 5, 10),
        (12, 4, 11),
        (13, 3, 12),
    ];
    for (i, &(y, x0, x1)) in rows.iter().enumerate() {
        for x in x0..=x1 {
            let c = if y == 13 {
                dark
            } else if i == 0 || x == x0 + 1 {
                light
            } else {
                base4
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
    // Granos sueltos encima.
    for &(x, y) in &[(5, 7), (10, 6), (7, 5), (12, 8)] {
        set_item_px(buf, icon, x, y, base4);
    }
}

/// Bolsa oscura de tinta (Fase 22A; wiki Ink_Sac_2011): saco con
/// nudo arriba y brillo lateral. Recreación pixel-art ORIGINAL.
fn draw_ink_sac(buf: &mut [u8], icon: usize) {
    let body = [44, 44, 54, 255];
    let dark = [26, 26, 34, 255];
    let shine = [84, 84, 98, 255];
    // Nudo (fila 3-4).
    for x in 7..9u16 {
        set_item_px(buf, icon, x, 3, dark);
        set_item_px(buf, icon, x, 4, body);
    }
    // Cuerpo ovalado (y=5..13).
    let rows: [(u16, u16, u16); 9] = [
        (5, 6, 9),
        (6, 5, 10),
        (7, 4, 11),
        (8, 3, 12),
        (9, 3, 12),
        (10, 3, 12),
        (11, 4, 11),
        (12, 5, 10),
        (13, 6, 9),
    ];
    for &(y, x0, x1) in rows.iter() {
        for x in x0..=x1 {
            let c = if x == x1 || y == 13 {
                dark
            } else if x == x0 + 1 && y < 11 {
                shine
            } else {
                body
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
}

/// Tres granos de cacao marrones (Fase 22A; wiki Cocoa_Beans_2011)
/// dispuestos en diagonal con una arruga oscura cada uno.
/// Recreación pixel-art ORIGINAL.
fn draw_cocoa_beans(buf: &mut [u8], icon: usize) {
    let bean = [124, 80, 44, 255];
    let crease = [76, 46, 24, 255];
    let shine = [160, 112, 68, 255];
    // Cada grano: óvalo 4×3 con arruga central.
    for &(cx, cy) in &[(4, 4), (7, 7), (10, 10)] {
        for dy in 0..3u16 {
            for dx in 0..4u16 {
                let x = cx + dx;
                let y = cy + dy;
                if x > 15 || y > 15 {
                    continue;
                }
                let c = if dy == 1 {
                    crease
                } else if dy == 0 && dx == 1 {
                    shine
                } else if dx == 3 || dy == 2 {
                    [96, 60, 32, 255]
                } else {
                    bean
                };
                set_item_px(buf, icon, x, y, c);
            }
        }
    }
}

/// Icono de cubo (Fase 11; wiki Bucket): cubo de metal con asa
/// arqueada; `content` = color de la superficie visible bajo el borde
/// (agua/lava/leche — Fase 18B). Recreación pixel-art ORIGINAL.
fn draw_bucket(buf: &mut [u8], icon: usize, content: Option<[u8; 4]>) {
    let rim = [212, 212, 220, 255];
    let rim_dark = [168, 168, 178, 255];
    let body = [148, 148, 158, 255];
    let edge = [102, 102, 114, 255];
    let shine = [188, 188, 198, 255];
    let handle = [122, 122, 132, 255];
    // Asa: arco sobre el borde.
    for &(x, y) in &[(4, 3), (5, 2), (6, 1), (7, 1), (8, 1), (9, 1), (10, 1), (11, 2), (12, 3)]
    {
        set_item_px(buf, icon, x, y, handle);
    }
    // Borde superior.
    for x in 3..13u16 {
        set_item_px(buf, icon, x, 4, rim);
        set_item_px(buf, icon, x, 5, rim_dark);
    }
    // Cuerpo trapezoidal (se estrecha hacia abajo).
    for y in 6..14u16 {
        let inset = (y - 5) / 3; // 0..2
        let l = 3 + inset;
        let r = 13 - inset;
        for x in l..=r {
            let c = if x == l || x == r {
                edge
            } else if x == l + 1 {
                shine
            } else {
                body
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
    // Fondo.
    for x in 5..11u16 {
        set_item_px(buf, icon, x, 14, edge);
    }
    // Contenido (agua/lava/leche): superficie visible bajo el borde.
    if let Some(cc) = content {
        for x in 4..12u16 {
            set_item_px(buf, icon, x, 6, cc);
        }
        for x in 5..11u16 {
            set_item_px(buf, icon, x, 7, cc);
        }
    }
}

/// Icono de pez (Fase 18C; wiki Raw_Fish/Cooked_Fish 2011): silueta
/// lateral con la cabeza a la IZQUIERDA — cuerpo elipsoidal, aleta
/// dorsal, hoces y cola bifurcada a la derecha. `base`/`light`/`dark`
/// son la paleta del lomo/brillo/sombra y `belly` el vientre claro.
/// Recreación pixel-art ORIGINAL (compartida por crudo 146 y cocido
/// 147 — solo cambian los colores y las marcas de cocción).
fn draw_fish(
    buf: &mut [u8],
    icon: usize,
    base: [u8; 4],
    light: [u8; 4],
    dark: [u8; 4],
    belly: [u8; 4],
) {
    // Cuerpo: filas y=5..10 con extremos recortados (elipse).
    for y in 5..=10u16 {
        let (x0, x1) = match y {
            5 | 10 => (6, 9),
            6 | 9 => (4, 10),
            _ => (3, 11),
        };
        for x in x0..=x1 {
            let c = if y <= 6 {
                light
            } else if y >= 9 {
                belly
            } else {
                base
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
    // Aleta dorsal (salteada sobre el lomo).
    for &(fx, fy) in &[(7u16, 4u16), (8, 4)] {
        set_item_px(buf, icon, fx, fy, dark);
    }
    // Hoces: oscuro en el borde izquierdo de las filas medias.
    for y in 6..=9u16 {
        let x0 = if y == 6 || y == 9 { 4 } else { 3 };
        set_item_px(buf, icon, x0, y, dark);
    }
    // Ojo (lado izquierdo de la cabeza).
    set_item_px(buf, icon, 5, 7, [28, 30, 40, 255]);
    set_item_px(buf, icon, 5, 6, light);
    // Línea de branquia detrás del ojo.
    set_item_px(buf, icon, 6, 7, dark);
    set_item_px(buf, icon, 6, 8, dark);
    // Cola bifurcada: lóbulos arriba/abajo + unión central.
    for &(tx, ty) in &[
        (12u16, 6u16),
        (13, 5),
        (12, 7),
        (12, 8),
        (12, 9),
        (13, 10),
        (12, 10),
    ] {
        set_item_px(buf, icon, tx, ty, if ty <= 6 || ty >= 10 { dark } else { base });
    }
}

/// Icono de vagoneta (vista lateral): aro + cuerpo trapezoide de hierro.
/// Lo comparten el icono Minecart (49), Minecart with Furnace (50) y
/// Minecart with Chest (52, Fase 12C).
fn draw_cart_icon(buf: &mut [u8], icon: usize) {
    // Cuerpo: se estrecha hacia abajo.
    for y in 7..13u16 {
        let shrink = if y >= 10 { 1 } else { 0 };
        let x0 = 2 + shrink;
        let x1 = 13 - shrink;
        for x in x0..=x1 {
            let c = if y == 12 {
                [86, 86, 94, 255]
            } else if x == x0 {
                [150, 150, 158, 255]
            } else {
                [120, 120, 128, 255]
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
    // Aro superior (más ancho que el cuerpo).
    for x in 1..15u16 {
        set_item_px(buf, icon, x, 5, [186, 186, 194, 255]);
        set_item_px(buf, icon, x, 6, [150, 150, 158, 255]);
    }
    // Sombra de la cavidad interior.
    for x in 4..12u16 {
        set_item_px(buf, icon, x, 7, [64, 64, 72, 255]);
    }
}

/// Blob de carne 16x16: elipse con jitter determinista (borde irregular),
/// zona clara arriba-izquierda, oscura abajo-derecha y vetas de grasa.
fn draw_meat_blob(
    buf: &mut [u8],
    icon: usize,
    base: [u8; 4],
    light: [u8; 4],
    dark: [u8; 4],
    seed: u64,
) {
    let mut rng = Rng::new(seed);
    for y in 0..TILE {
        for x in 0..TILE {
            // Elipse centrada en (7.5, 8.5), radios 5.5 x 4.5.
            let dx = (x as f32 - 7.5) / 5.5;
            let dy = (y as f32 - 8.5) / 4.5;
            let jitter = rng.range(-3, 4) as f32 / 25.0;
            if dx * dx + dy * dy <= 1.0 + jitter {
                let mut c = base;
                if x + y < 13 {
                    c = light;
                }
                if x >= 11 || y >= 11 {
                    c = dark;
                }
                set_item_px(buf, icon, x, y, c);
            }
        }
    }
    // Vetas de grasa: píxeles claros deterministas.
    for &(x, y) in &[(4, 7), (6, 9), (9, 6), (10, 9)] {
        set_item_px(buf, icon, x, y, light);
    }
}

/// Muslo de pollo 16x16 (iconos 26/27): carne arriba-derecha + hueso
/// blanco abajo-izquierda con la perilla.
fn draw_drumstick(buf: &mut [u8], icon: usize, meat: [u8; 4], meat_light: [u8; 4]) {
    let bone = [238, 232, 214, 255];
    let bone_dark = [196, 188, 166, 255];
    // Carne: elipse centrada en (9, 6).
    for y in 1..=10u16 {
        for x in 4..=14u16 {
            let dx = (x as f32 - 9.0) / 4.8;
            let dy = (y as f32 - 6.0) / 4.4;
            if dx * dx + dy * dy <= 1.0 {
                let c = if x + y < 14 { meat_light } else { meat };
                set_item_px(buf, icon, x, y, c);
            }
        }
    }
    // Hueso: diagonal hacia abajo-izquierda + perilla.
    for k in 0..4u16 {
        set_item_px(buf, icon, 6 - k, 9 + k, bone);
        set_item_px(buf, icon, 7 - k, 10 + k, if k == 0 { bone_dark } else { bone });
    }
    set_item_px(buf, icon, 2, 13, bone);
    set_item_px(buf, icon, 3, 13, bone_dark);
    set_item_px(buf, icon, 2, 12, bone_dark);
}

/// Mango diagonal común de pico/hacha/pala (marrón, grosor 2), de
/// (4,11) a (9,6).
fn draw_tool_handle(buf: &mut [u8], icon: usize) {
    for k in 0..6u16 {
        let x = 4 + k;
        let y = 11 - k;
        let c = if k % 2 == 0 {
            [150, 110, 60, 255]
        } else {
            [120, 86, 46, 255]
        };
        set_item_px(buf, icon, x, y, c);
        set_item_px(buf, icon, x + 1, y, c);
    }
}

/// Pico (madera/piedra/hierro/diamante): silueta reconocible de pico —
/// cabeza en ARCO ancha (filas 2..8, columnas 2..13) con dos cuernos
/// que bajan a los lados y un mango diagonal de 2 px que sale del centro
/// del arco (7..8, 6) hasta la esquina inferior izquierda (0..1, 13).
/// Antes la cabeza era un arco fino de 2 filas descentrado respecto al
/// mango (parecía un bastón torcido) y el mango compartido era más
/// corto; ahora el pico llena casi todo el icono de 16×16 y se lee como
/// pico tanto en la hotbar/inventario como en la mano.
fn draw_pick_head(buf: &mut [u8], icon: usize, base: [u8; 4], light: [u8; 4], dark: [u8; 4]) {
    // Mango diagonal (2 px de grosor) desde el centro del arco hacia
    // abajo-izquierda, alternando dos tonos de madera.
    for k in 0..8u16 {
        let x = 8 - k;
        let y = 6 + k;
        let c = if (x + y) % 2 == 0 {
            [150, 110, 60, 255]
        } else {
            [118, 84, 44, 255]
        };
        set_item_px(buf, icon, x, y, c);
        if x > 0 {
            set_item_px(buf, icon, x - 1, y, c);
        }
    }
    // Cabeza: arco con brillo arriba (filas 2-3), cuerpo (4-6) y
    // cuernos en sombra abajo (7-8). El centro (7..8, 4..5) une el
    // arco con el mango.
    let light_px: [(u16, u16); 14] = [
        (5, 2), (6, 2), (7, 2), (8, 2), (9, 2), (10, 2),
        (4, 3), (5, 3), (6, 3), (7, 3), (8, 3), (9, 3), (10, 3), (11, 3),
    ];
    let base_px: [(u16, u16); 26] = [
        (3, 4), (4, 4), (5, 4), (6, 4), (7, 4), (8, 4), (9, 4), (10, 4), (11, 4), (12, 4),
        (2, 5), (3, 5), (4, 5), (5, 5), (7, 5), (8, 5), (10, 5), (11, 5), (12, 5), (13, 5),
        (2, 6), (3, 6), (4, 6), (11, 6), (12, 6), (13, 6),
    ];
    let dark_px: [(u16, u16); 8] = [
        (2, 7), (3, 7), (12, 7), (13, 7),
        (2, 8), (3, 8), (12, 8), (13, 8),
    ];
    for &(x, y) in &base_px {
        set_item_px(buf, icon, x, y, base);
    }
    for &(x, y) in &light_px {
        set_item_px(buf, icon, x, y, light);
    }
    for &(x, y) in &dark_px {
        set_item_px(buf, icon, x, y, dark);
    }
}

/// Cabeza de hacha: cuerpo macizo en la esquina superior-derecha con cuello
/// hacia el mango.
fn draw_axe_head(buf: &mut [u8], icon: usize, base: [u8; 4], light: [u8; 4], dark: [u8; 4]) {
    for y in 2..=6u16 {
        let (x0, x1) = match y {
            2 => (8, 11),
            3 | 4 => (7, 12),
            5 => (8, 11),
            _ => (9, 10), // cuello hacia el mango
        };
        for x in x0..=x1 {
            let c = if x == x1 {
                dark
            } else if x <= x0 + 1 {
                light
            } else {
                base
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
}

/// Cabeza de pala: paleta pequeña en la esquina superior-derecha con cuello.
fn draw_shovel_head(buf: &mut [u8], icon: usize, base: [u8; 4], light: [u8; 4], dark: [u8; 4]) {
    for y in 2..=6u16 {
        let (x0, x1) = match y {
            2 => (9, 11),
            3 | 4 => (8, 12),
            5 => (9, 11),
            _ => (10, 10), // cuello hacia el mango
        };
        for x in x0..=x1 {
            let c = if y == 2 {
                light
            } else if x == x1 {
                dark
            } else {
                base
            };
            set_item_px(buf, icon, x, y, c);
        }
    }
}

/// Cabeza de azada (Fase 18A; wiki Hoe_2011): hoja horizontal arriba +
/// púa hacia abajo en el extremo derecho, conectada al tope del mango
/// diagonal (draw_tool_handle). Recreación pixel-art ORIGINAL.
fn draw_hoe_head(buf: &mut [u8], icon: usize, base: [u8; 4], light: [u8; 4], dark: [u8; 4]) {
    // Cuello desde el tope del mango (y=5) hacia la hoja.
    set_item_px(buf, icon, 9, 4, base);
    set_item_px(buf, icon, 10, 4, dark);
    // Hoja horizontal (fila 3): borde izquierdo en sombra.
    for x in 5..=13u16 {
        let c = if x == 5 { dark } else { base };
        set_item_px(buf, icon, x, 3, c);
    }
    // Brillo de la hoja (fila 2).
    for x in 7..=12u16 {
        set_item_px(buf, icon, x, 2, light);
    }
    // Púa hacia abajo en el extremo derecho.
    set_item_px(buf, icon, 13, 4, dark);
    set_item_px(buf, icon, 14, 4, dark);
}

/// Espada: hoja diagonal de 2 px + guarda + empuñadura (no lleva mango de
/// herramienta; la hoja ES la diagonal).
fn draw_sword(buf: &mut [u8], icon: usize, base: [u8; 4], light: [u8; 4], dark: [u8; 4]) {
    for k in 0..8u16 {
        let x = 4 + k;
        let y = 11 - k;
        set_item_px(buf, icon, x, y, base);
        set_item_px(buf, icon, x + 1, y, light);
    }
    // Punta.
    set_item_px(buf, icon, 12, 3, light);
    set_item_px(buf, icon, 13, 4, light);
    // Guarda.
    set_item_px(buf, icon, 3, 10, dark);
    set_item_px(buf, icon, 4, 12, dark);
    set_item_px(buf, icon, 5, 12, dark);
    // Empuñadura + pommel.
    set_item_px(buf, icon, 2, 11, [120, 86, 46, 255]);
    set_item_px(buf, icon, 3, 12, [150, 110, 60, 255]);
    set_item_px(buf, icon, 2, 13, [90, 64, 34, 255]);
}

/// Textura de iconos de ítems (filtro Nearest, igual que el atlas).
pub fn build_item_icons_texture() -> Texture2D {
    let buf = generate_item_icons_buffer();
    let tex = Texture2D::from_rgba8(ITEM_ICONS_W, ITEM_ICONS_H, &buf);
    tex.set_filter(FilterMode::Nearest);
    tex
}

/// Rectángulo UV de un icono de ítem (rejilla 4x4), con margen anti-bleeding.
pub fn item_icon_uv(index: usize) -> (f32, f32, f32, f32) {
    let col = (index as u16) % ITEM_ICON_COLS;
    let row = (index as u16) / ITEM_ICON_COLS;
    let inset_u = 0.02 / ITEM_ICONS_W as f32;
    let inset_v = 0.02 / ITEM_ICONS_H as f32;
    let u0 = (col as f32 * TILE as f32) / ITEM_ICONS_W as f32 + inset_u;
    let v0 = (row as f32 * TILE as f32) / ITEM_ICONS_H as f32 + inset_v;
    let u1 = ((col as f32 + 1.0) * TILE as f32) / ITEM_ICONS_W as f32 - inset_u;
    let v1 = ((row as f32 + 1.0) * TILE as f32) / ITEM_ICONS_H as f32 - inset_v;
    (u0, v0, u1, v1)
}

/// Rectángulo en píxeles de un icono de ítem (para `draw_texture_ex` + source
/// en el HUD/inventario).
#[inline]
pub fn item_icon_rect(index: usize) -> (f32, f32, f32, f32) {
    let (ox, oy) = item_icon_origin(index);
    (ox as f32, oy as f32, TILE as f32, TILE as f32)
}

/// Rectángulo UV de un tile del atlas, con un pequeño margen para evitar
/// "bleeding" entre tiles adyacentes. Devuelve (u0, v0, u1, v1).
pub fn tile_uv(index: usize) -> (f32, f32, f32, f32) {
    let col = (index as u16) % ATLAS_COLS;
    let row = (index as u16) / ATLAS_COLS;
    let inset_u = 0.02 / ATLAS_W as f32;
    let inset_v = 0.02 / ATLAS_H as f32;
    let u0 = (col as f32 * TILE as f32) / ATLAS_W as f32 + inset_u;
    let v0 = (row as f32 * TILE as f32) / ATLAS_H as f32 + inset_v;
    let u1 = ((col as f32 + 1.0) * TILE as f32) / ATLAS_W as f32 - inset_u;
    let v1 = ((row as f32 + 1.0) * TILE as f32) / ATLAS_H as f32 - inset_v;
    (u0, v0, u1, v1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_buffer_has_correct_size() {
        let buf = generate_atlas();
        assert_eq!(buf.len(), (ATLAS_W as usize) * (ATLAS_H as usize) * 4);
    }

    #[test]
    fn no_magenta_leftovers() {
        // Ningún tile debería quedar sin cubrir (magenta = sin rellenar).
        let buf = generate_atlas();
        for i in 0..tile::COUNT {
            let (ox, oy) = tile_origin(i);
            for y in 0..TILE {
                for x in 0..TILE {
                    let p =
                        (((oy + y) as usize) * (ATLAS_W as usize) + ((ox + x) as usize)) * 4;
                    assert!(
                        !(buf[p] == 255 && buf[p + 1] == 0 && buf[p + 2] == 255),
                        "tile {} tiene píxel sin cubrir en ({},{})",
                        i,
                        x,
                        y
                    );
                }
            }
        }
    }

    #[test]
    fn uv_rects_in_range() {
        for i in 0..tile::COUNT {
            let (u0, v0, u1, v1) = tile_uv(i);
            assert!(u0 >= 0.0 && u1 <= 1.0 && v0 >= 0.0 && v1 <= 1.0);
            assert!(u1 > u0 && v1 > v0);
        }
    }

    #[test]
    fn portal_tile_is_animated_purple_vortex() {
        // Wiki Nether Portal: "purple ... vortex animated block". Los
        // 4 fotogramas son púrpura dominante (b > r > g) y DIFIEREN
        // entre sí (la espiral rota 90° por frame).
        let mut prev: Option<Vec<u8>> = None;
        for frame in 0..4u8 {
            let px = portal_tile_pixels(frame);
            let mut purple = 0usize;
            for p in px.chunks(4) {
                let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
                if b > r + 10 && r > g + 8 {
                    purple += 1;
                }
                assert_eq!(p[3], 255);
            }
            assert!(
                purple >= 150,
                "frame {}: solo {} px púrpura",
                frame,
                purple
            );
            if let Some(p) = &prev {
                assert_ne!(p, &px, "los frames {} y {} son idénticos", frame - 1, frame);
            }
            prev = Some(px);
        }
    }

    #[test]
    fn item_icons_buffer_layout() {
        let buf = generate_item_icons_buffer();
        assert_eq!(buf.len(), (ITEM_ICONS_W as usize) * (ITEM_ICONS_H as usize) * 4);
        let px = |icon: usize, x: u16, y: u16| {
            let (ox, oy) = item_icon_origin(icon);
            let i = (((oy + y) as usize) * (ITEM_ICONS_W as usize) + ((ox + x) as usize)) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // Fondo transparente fuera de los iconos.
        assert_eq!(px(0, 0, 0).3, 0);
        // Coal: centro oscuro opaco.
        assert_eq!(px(0, 8, 8).3, 255);
        assert!(px(0, 8, 8).0 < 60);
        // Diamond: centro cian.
        assert_eq!(px(1, 7, 7).3, 255);
        assert!(px(1, 7, 7).2 > 180, "cian en el canal azul");
        // Apple: rojo en el cuerpo.
        assert_eq!(px(2, 7, 10).3, 255);
        assert!(px(2, 7, 10).0 > 180, "rojo en el canal rojo");
        // Stick: marrón en la diagonal.
        assert_eq!(px(3, 5, 10).3, 255);
        assert!(px(3, 5, 10).0 > px(3, 5, 10).2, "marrón: más rojo que azul");
        // Fase 6: Iron Ingot opaco y plateado en el centro.
        assert_eq!(px(4, 8, 7).3, 255);
        assert!(px(4, 8, 7).0 > 180 && px(4, 8, 7).2 > 180, "lingote plateado");
        // Fase 6: cada herramienta tiene píxeles opacos (cabeza + mango).
        for icon in 5..=20 {
            // Mango diagonal: los picos (5/9/13/17) llevan mango propio
            // más largo (pasa por (4,9)); hachas/palas/espadas siguen
            // con el mango común (5,10).
            let mango = if (icon - 5) % 4 == 0 {
                (4u16, 9u16)
            } else {
                (5, 10)
            };
            assert_eq!(
                px(icon, mango.0, mango.1).3,
                255,
                "icono {} sin mango en {:?}",
                icon,
                mango
            );
            // Cabeza: al menos un píxel opaco en la mitad superior.
            let mut opacos = 0;
            for y in 0..8 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 8, "icono {} con poca cabeza ({} px)", icon, opacos);
        }
        // Paletas por material: madera marrón, piedra gris, hierro claro,
        // diamante cian (píxel de la cabeza de cada pico).
        assert!(px(5, 7, 2).0 > px(5, 7, 2).2, "madera: marrón");
        assert_eq!(px(9, 7, 2).0, px(9, 7, 2).2, "piedra: gris");
        assert!(px(13, 7, 2).0 > 200, "hierro: claro");
        assert!(px(17, 7, 2).2 > 200 && px(17, 7, 2).1 > 200, "diamante: cian");
        // Fase 9: cada ítem de comida (21..28) tiene píxeles opacos.
        for icon in 21..=28 {
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 16, "icono de comida {} casi vacío ({})", icon, opacos);
        }
        // Fase 10: cada icono nuevo (29..37) tiene píxeles opacos.
        for icon in 29..=37 {
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 12, "icono {} casi vacío ({})", icon, opacos);
        }
        // String: hilo claro en la diagonal.
        assert_eq!(px(29, 5, 10).3, 255);
        // Wheat (36): dorado en el tallo/granos.
        assert_eq!(px(36, 8, 6).3, 255);
        // Fase 11: los cubos (38..=40) tienen píxeles opacos.
        for icon in 38..=40 {
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 12, "icono {} casi vacío ({})", icon, opacos);
        }
        // Fase 12: los iconos de redstone (41..=48) tienen píxeles
        // opacos.
        for icon in 41..=48 {
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 12, "icono {} casi vacío ({})", icon, opacos);
        }
        // Fase 12B/12C/13A: vagoneta (49), vagoneta con horno (50),
        // lingote de oro (51), vagoneta con cofre (52), sílex (53) y
        // sílex y acero (54) tienen píxeles opacos; el hueco restante
        // (55..63) queda transparente (rejilla 4x16 = 64 slots con 55
        // ítems).
        for icon in 49..55 {
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 16, "icono {} casi vacío ({})", icon, opacos);
        }
        assert_eq!(px(49, 8, 8).3, 255, "cuerpo de la vagoneta");
        assert_eq!(px(50, 8, 3).3, 255, "caja de fuego del horno");
        assert_eq!(px(51, 8, 7).3, 255, "lingote de oro");
        assert_eq!(px(52, 8, 1).3, 255, "caja del cofre de la vagoneta");
        // Fase 13A: la esquirla de sílex (53) y el batidor de acero (54).
        assert_eq!(px(53, 7, 6).3, 255, "cuerpo del sílex");
        assert_eq!(px(54, 8, 7).3, 255, "banda del batidor de acero");
        assert!(
            px(52, 6, 1).0 > px(52, 6, 1).2,
            "marrón en el canal rojo (caja del cofre)"
        );
        assert_eq!(px(52, 8, 9).3, 255, "cuerpo de la vagoneta debajo");
        assert_eq!(px(53, 8, 8).3, 0);
    }

    #[test]
    fn fase15c_splash_icons_retort_y_gotas() {
        // Wiki Splash Potion: "Their flask has a different shape than
        // the original, resembling more of a Retort-type flask". Los
        // iconos 84-98 (rejilla 4x25) deben: (a) tener píxeles
        // opacos, (b) el aro superior del retort (fila 1: x=4..11),
        // (c) gotas del líquido salpicando y (d) DIFERIR de la silueta
        // bebible (cuello estrecho (5,10) en fila 1, sin gotas).
        let buf = generate_item_icons_buffer();
        let px = |icon: usize, x: u16, y: u16| {
            let (ox, oy) = item_icon_origin(icon);
            let i = (((oy + y) as usize) * (ITEM_ICONS_W as usize) + ((ox + x) as usize)) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        for icon in 84..=98 {
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(opacos >= 16, "splash {} casi vacío ({})", icon, opacos);
        }
        // Retort (splash swiftness, 87): aro ancho en fila 1.
        assert_eq!(px(87, 4, 1).3, 255, "aro superior del retort");
        assert_eq!(px(87, 11, 1).3, 255);
        // Gotas del líquido amarillo en zonas exteriores.
        assert_eq!(px(87, 1, 3).3, 255, "gota salpicada");
        assert!(px(87, 1, 3).0 > 200, "gota amarilla: rojo alto");
        assert_eq!(px(87, 14, 5).3, 255);
        // La bebible (72, mismo líquido) NO tiene aro ancho ni gotas.
        assert_eq!(px(72, 4, 1).3, 0, "cuello bebible: x=4 transparente");
        assert_eq!(px(72, 1, 3).3, 0, "bebible sin gotas");
        // Fondo transparente fuera del frasco (sin magenta: el buffer
        // de iconos nace a cero, a diferencia del atlas de bloques).
        assert_eq!(px(98, 0, 0).3, 0);
    }

    /// Bug #4 (flores/bloques con textura transparente): política de
    /// alfa del atlas de BLOQUES que usa el pase opaco con el material
    /// «cutout» (alpha test umbral 0.5). Todos los tiles con
    /// transparencia son binarios (alfa 0 o 255) SALVO el cristal
    /// (interior 34 → se descarta; brillo 150 → se conserva). Ningún
    /// tile tiene alfa parcial cerca del umbral que pudiera cambiar
    /// de lado con el redondeo. Los tiles de plantas (flores, hierba
    /// alta, cultivos, setas, fuego, brewing stand, barras, escalera,
    /// spawner, nether wart) tienen alfa 0 real (no magenta de relleno).
    /// 17-dic-2026 (pedido del usuario): los tiles de antorcha (normal y
    /// de redstone) tienen fondo TRANSPARENTE (alfa 0) con el palo/llama
    /// opacos — antes eran cuadrados opacos con fondo oscuro (parecían
    /// bloques). El material «cutout» descarta el fondo al dibujarlas.
    #[test]
    fn torch_tiles_have_transparent_background() {
        let buf = generate_atlas();
        for t in [tile::TORCH, tile::RS_TORCH_OFF, tile::RS_TORCH_ON] {
            let (ox, oy) = tile_origin(t);
            let px = |x: u16, y: u16| -> [u8; 4] {
                let i = (((oy + y) as usize) * (ATLAS_W as usize)
                    + ((ox + x) as usize))
                    * 4;
                [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
            };
            assert_eq!(px(0, 0)[3], 0, "esquina transparente (tile {})", t);
            assert_eq!(px(15, 15)[3], 0, "esquina transparente");
            assert_eq!(px(7, 10)[3], 255, "palo opaco (tile {})", t);
            assert_eq!(px(8, 12)[3], 255, "palo opaco");
            // Algún píxel de llama/bud opaco en la zona superior.
            let lit = (2..=6)
                .any(|y| (6..=9).any(|x| px(x, y)[3] == 255 && px(x, y)[0] > 100));
            assert!(lit, "llama visible en tile {}", t);
        }
    }

    #[test]
    fn atlas_alpha_policy_is_binary_except_glass() {
        let buf = generate_atlas();
        let mut con_alfa_cero = 0usize;
        for t in 0..tile::COUNT {
            let (ox, oy) = tile_origin(t);
            let mut ceros = 0usize;
            let mut parciales: Vec<u8> = Vec::new();
            for y in 0..TILE {
                for x in 0..TILE {
                    let i = (((oy + y) as usize) * (ATLAS_W as usize)
                        + (ox + x) as usize)
                        * 4;
                    let a = buf[i + 3];
                    if a == 0 {
                        ceros += 1;
                    } else if a != 255 {
                        parciales.push(a);
                    }
                }
            }
            if ceros > 0 {
                con_alfa_cero += 1;
            }
            if t == tile::GLASS {
                // Interior translúcido (34, < 0.5 umbral → descartado)
                // + brillo (150, > 0.5 → visible).
                assert!(parciales.contains(&34), "GLASS: interior alfa 34");
                assert!(parciales.contains(&150), "GLASS: brillo alfa 150");
                for &a in &parciales {
                    assert!(
                        a < 128 || a >= 150,
                        "GLASS: alfa {} junto al umbral 0.5",
                        a
                    );
                }
            } else if matches!(
                t,
                tile::WATER_FLOW | tile::WATER_STILL | tile::LAVA_FLOW | tile::LAVA_STILL
            ) {
                // Fluidos: NO van en el pase opaco (mallas de fluidos con
                // el material por defecto, blend alfa). El agua tiene alfa
                // 188 a propósito (semitransparente).
                if matches!(t, tile::WATER_FLOW | tile::WATER_STILL) {
                    assert!(parciales.contains(&188), "agua: alfa 188");
                }
            } else {
                assert!(
                    parciales.is_empty(),
                    "tile {} tiene alfa parcial {:?} (debe ser 0/255)",
                    t,
                    &parciales[..parciales.len().min(6)]
                );
            }
        }
        // Hay varios tiles con transparencia binaria (plantas, etc.).
        assert!(
            con_alfa_cero >= 15,
            "esperados >= 15 tiles con alfa 0, hay {}",
            con_alfa_cero
        );
        // Las flores/hierba del bug tienen alfa 0 real en sus esquinas.
        for t in [tile::ROSE, tile::DANDELION, tile::TALL_GRASS] {
            let (ox, oy) = tile_origin(t);
            let i = ((oy as usize) * (ATLAS_W as usize) + ox as usize) * 4;
            assert_eq!(buf[i + 3], 0, "tile {} esquina transparente", t);
        }
    }

    /// Picos (iconos 5, 9, 13, 17): silueta de pico reconocible — cabeza
    /// en arco ancha en la parte superior (filas 2..8, columnas 2..13,
    /// con cuernos a ambos lados y hueco interior) y mango diagonal de
    /// 2 px hasta la esquina inferior izquierda. Antes la cabeza era un
    /// arco fino descentrado que parecía un bastón.
    #[test]
    fn pickaxe_icons_have_wide_arched_head_and_diagonal_handle() {
        let buf = generate_item_icons_buffer();
        let px = |icon: usize, x: u16, y: u16| {
            let (ox, oy) = item_icon_origin(icon);
            let i = (((oy + y) as usize) * (ITEM_ICONS_W as usize)
                + ((ox + x) as usize))
                * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        for &icon in &[5usize, 9, 13, 17] {
            // Cabeza: arco ancho (fila 4 de x=3 a x=12) con brillo arriba.
            for x in 3..=12u16 {
                assert_eq!(px(icon, x, 4).3, 255, "icono {}: arco fila 4 x={}", icon, x);
            }
            // Cuernos a ambos lados (columnas 2 y 13, filas 5..8).
            for y in 5..=8u16 {
                assert_eq!(px(icon, 2, y).3, 255, "icono {}: cuerno izq y={}", icon, y);
                assert_eq!(px(icon, 13, y).3, 255, "icono {}: cuerno der y={}", icon, y);
            }
            // Hueco interior del arco (entre cuernos, fila 7): x=4 y x=11
            // transparentes — sin hueco no se leería como pico.
            assert_eq!(px(icon, 4, 7).3, 0, "icono {}: hueco interior izq", icon);
            assert_eq!(px(icon, 11, 7).3, 0, "icono {}: hueco interior der", icon);
            // Mango diagonal (2 px) hasta abajo-izquierda.
            for &(x, y) in &[(7u16, 6u16), (6, 7), (5, 8), (4, 9), (3, 10), (2, 11), (1, 12), (0, 13)] {
                assert_eq!(px(icon, x, y).3, 255, "icono {}: mango ({},{})", icon, x, y);
            }
            // Masa total: el pico llena el icono (mucho más que los ~40 px
            // del arco fino anterior).
            let mut opacos = 0;
            for y in 0..16 {
                for x in 0..16 {
                    if px(icon, x, y).3 == 255 {
                        opacos += 1;
                    }
                }
            }
            assert!(
                (60..=70).contains(&opacos),
                "icono {}: {} px opacos (esperado ~64)",
                icon,
                opacos
            );
        }
    }

    #[test]
    fn fase16a_bow_icon() {
        // Fase 16A (wiki Bow 2011): icono 99 = arco curvo de madera
        // + cuerda vertical. Última celda de la rejilla 4x25 (llena).
        let buf = generate_item_icons_buffer();
        let px = |icon: usize, x: u16, y: u16| {
            let (ox, oy) = item_icon_origin(icon);
            let i = (((oy + y) as usize) * (ITEM_ICONS_W as usize) + ((ox + x) as usize)) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // Cuerda vertical en x=11 (clara, opaca) de y=2 a y=13.
        for y in 2..=13u16 {
            assert_eq!(px(99, 11, y).3, 255, "cuerda rota en y={}", y);
            assert!(px(99, 11, y).0 > 200 && px(99, 11, y).2 > 180,
                    "cuerda clara en y={}", y);
        }
        // Brazo de madera en el vértice de la parábola (x=6, centro).
        assert_eq!(px(99, 6, 7).3, 255);
        assert!(px(99, 6, 7).0 > px(99, 6, 7).2, "madera: más rojo que azul");
        // Puntas del brazo tocando la cuerda (y=2 y y=13 en x=10).
        assert_eq!(px(99, 10, 2).3, 255);
        assert_eq!(px(99, 10, 13).3, 255);
        // Empúñadura central más oscura que la madera.
        assert!(px(99, 6, 7).0 < 120, "empúñadura oscura");
        // Fondo transparente fuera del arco (rejilla llena: sin magenta).
        assert_eq!(px(99, 0, 0).3, 0);
        assert_eq!(px(99, 15, 15).3, 0);
    }

    /// Fase 16B: los 16 iconos de armadura (100-115) están pintados —
    /// forma + familia de color del material — y la rejilla 4x29 sigue
    /// llena (sin magenta ni celdas vacías).
    #[test]
    fn fase16b_armor_icons() {
        let buf = generate_item_icons_buffer();
        let px = |icon: usize, x: u16, y: u16| {
            let (ox, oy) = item_icon_origin(icon);
            let i = (((oy + y) as usize) * (ITEM_ICONS_W as usize) + ((ox + x) as usize)) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        for m in 0..4usize {
            // Familias de color por material (base del helper).
            let (r_min, g_min, b_min) = match m {
                0 => (120, 70, 30),   // cuero: marrón cálido.
                1 => (180, 180, 180), // hierro: gris claro.
                2 => (200, 180, 10),  // oro: amarillo.
                _ => (60, 180, 170),  // diamante: verde-azulado.
            };
            for p in 0..4usize {
                let icon = 100 + m * 4 + p;
                // Punto central de la pieza: opaco y del material.
                let (cx, cy) = match p {
                    0 => (6, 5),  // cúpula del yelmo.
                    1 => (6, 8),  // torso de la pechera.
                    2 => (4, 3),  // cinturilla de las pildoras.
                    _ => (3, 8),  // caña de la bota.
                };
                let c = px(icon, cx, cy);
                assert_eq!(c.3, 255, "icono {} pieza {}: vacío", icon, p);
                assert!(c.0 >= r_min && c.1 >= g_min && c.2 >= b_min,
                        "icono {} pieza {}: color {:?} fuera de familia", icon, p, c);
                // Esquina fuera de la forma: transparente.
                assert_eq!(px(icon, 0, 0).3, 0, "icono {} pieza {}: fondo", icon, p);
            }
            // Diferencias de forma entre piezas (huecos característicos).
            let cap = 100 + m * 4;
            let tunic = cap + 1;
            let pants = cap + 2;
            let boots = cap + 3;
            // Yelmo: solapas laterales en y=10, centro de la cara vacío.
            assert_eq!(px(cap, 3, 10).3, 255, "solapa del yelmo");
            assert_eq!(px(cap, 12, 10).3, 255);
            // Pechera: hombros anchos (x=2) pero torso estrecho (x=4).
            assert_eq!(px(tunic, 2, 3).3, 255, "hombro de la pechera");
            assert_eq!(px(tunic, 1, 8).3, 0, "fuera del torso");
            assert_eq!(px(tunic, 4, 8).3, 255);
            // Pildoras: dos piernas con hueco central (x=7-8).
            assert_eq!(px(pants, 4, 10).3, 255, "pierna izquierda");
            assert_eq!(px(pants, 10, 10).3, 255, "pierna derecha");
            assert_eq!(px(pants, 7, 10).3, 0, "hueco entre piernas");
            // Botas: dos pies con hueco central (x=7-8).
            assert_eq!(px(boots, 2, 12).3, 255, "pie izquierdo");
            assert_eq!(px(boots, 12, 12).3, 255, "pie derecho");
            assert_eq!(px(boots, 7, 12).3, 0, "hueco entre pies");
        }
        // Diamante (teal: azul >> rojo) frente al hierro (gris neutro).
        let dia = px(112, 6, 5);
        let iron = px(104, 6, 5);
        assert!(dia.2 > dia.0 + 50, "diamante teal: azul {} > rojo {}", dia.2, dia.0);
        assert!(iron.0 + 20 >= iron.2, "hierro gris: rojo {} ~= azul {}", iron.0, iron.2);
    }

    #[test]
    fn item_icon_uv_in_range() {
        // Rejilla COMPLETA (4x25=100 desde 15C/16A; antes solo 0..64).
        for i in 0..(ITEM_ICON_COLS as usize * ITEM_ICON_ROWS as usize) {
            let (u0, v0, u1, v1) = item_icon_uv(i);
            assert!(u0 >= 0.0 && u1 <= 1.0 && v0 >= 0.0 && v1 <= 1.0);
            assert!(u1 > u0 && v1 > v0);
        }
    }

    #[test]
    fn hearts_buffer_layout() {
        let buf = generate_hearts_buffer();
        assert_eq!(buf.len(), (HEART_W as usize * 3 * HEART_H as usize) * 4);
        let px = |x: u16, y: u16| {
            let i = ((y * HEART_W * 3 + x) as usize) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // Corazón lleno: rojo en la protuberancia, transparente fuera.
        assert_eq!(px(1, 0).0, 230);
        assert_eq!(px(0, 0).3, 0);
        // Brillo blanco en la posición clásica.
        assert_eq!(px(1, 1), (255, 255, 255, 255));
        // Corazón medio (tile en x=9): izquierda roja, derecha oscura.
        assert_eq!(px(9 + 1, 2).0, 230);
        assert_eq!(px(9 + 6, 2).0, 58);
        // Corazón vacío (tile en x=18): todo oscuro.
        assert_eq!(px(18 + 1, 2).0, 58);
        assert_eq!(px(18 + 1, 2).3, 255);
    }

    /// Fase 17A (wiki Hardcore trivia: «the heart icons of the life
    /// gauge are different»): la variante DORADA usa el MISMO layout
    /// de 3 tiles pero con relleno dorado en vez de rojo.
    #[test]
    fn hearts_buffer_gold_fase17a() {
        let buf = generate_hearts_buffer_color([255, 195, 40]);
        assert_eq!(buf.len(), (HEART_W as usize * 3 * HEART_H as usize) * 4);
        let px = |x: u16, y: u16| {
            let i = ((y * HEART_W * 3 + x) as usize) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // Corazón lleno: DORADO en la protuberancia (no rojo).
        assert_eq!(px(1, 0), (255, 195, 40, 255));
        // Brillo blanco intacto en la posición clásica.
        assert_eq!(px(1, 1), (255, 255, 255, 255));
        // Corazón medio (tile en x=9): izquierda dorada, derecha oscura.
        assert_eq!(px(9 + 1, 2), (255, 195, 40, 255));
        assert_eq!(px(9 + 6, 2).0, 58);
        // Corazón vacío (tile en x=18): todo oscuro.
        assert_eq!(px(18 + 1, 2).0, 58);
        // El rojo original sigue intacto (no se pisó la variante).
        let red = generate_hearts_buffer();
        let i = (1usize) * 4;
        assert_eq!(red[i], 230);
    }

    /// Fase 16B (wiki Armor: "a separate health bar"): el texto de
    /// escudos tiene 3 tiles de 9x9 (lleno, medio, vacío), misma
    /// convención que los corazones.
    #[test]
    fn armor_buffer_layout_fase16b() {
        let buf = generate_armor_buffer();
        assert_eq!(buf.len(), (ARMOR_W as usize * 3 * ARMOR_H as usize) * 4);
        let px = |x: u16, y: u16| {
            let i = ((y * ARMOR_W * 3 + x) as usize) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // Tile 0 (lleno): plata dentro de la máscara, transparente fuera.
        assert_eq!(px(0, 0).3, 0); // fuera de la máscara (esquina).
        assert_eq!(px(1, 0), (222, 222, 222, 255)); // dentro: plata.
        assert_eq!(px(1, 1), (255, 255, 255, 255)); // brillo blanco.
        // Tile 1 (medio, en x=9): cols 0-3 encendidas, el resto oscuro.
        assert_eq!(px(9 + 1, 2).0, 222);
        assert_eq!(px(9 + 6, 2).0, 58);
        // Tile 2 (vacío, en x=18): todo oscuro dentro de la máscara.
        assert_eq!(px(18 + 4, 0).0, 58);
        assert_eq!(px(18 + 4, 0).3, 255);
        assert_eq!(px(18 + 0, 0).3, 0);
    }

    #[test]
    fn hunger_buffer_layout_fase9() {
        // Fase 9 (wiki Hunger): el texto de muslos tiene 3 tiles de 9x9
        // (lleno, medio, vacío) con fondo transparente fuera de la máscara.
        let buf = generate_hunger_buffer();
        assert_eq!(buf.len(), (HUNGER_W as usize * 3 * HUNGER_H as usize) * 4);
        let px = |tile: usize, x: u16, y: u16| {
            let i = ((y * HUNGER_W * 3 + (tile as u16) * HUNGER_W + x) as usize) * 4;
            (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
        };
        // Tile 0 (lleno): la máscara enciende píxeles opacos.
        assert_eq!(px(0, 4, 0).3, 255); // fila 0, col 4 encendida.
        assert_eq!(px(0, 0, 0).3, 0); // fuera de la máscara: transparente.
        // Tile 1 (medio): solo las columnas 0-3 se iluminan; el resto oscuro.
        assert_eq!(px(1, 2, 2).3, 255); // dentro de la máscara, col < 4.
        assert_eq!(px(1, 6, 1).0, 58); // col >= 4: oscuro (58).
        // Tile 2 (vacío): todo oscuro (nunca transparente dentro de la máscara).
        assert_eq!(px(2, 4, 0).0, 58);
        assert_eq!(px(2, 4, 0).3, 255);
        // El hueso (diagonal inferior-izquierda) es claro en el tile lleno.
        assert!(px(0, 2, 6).0 > 200 && px(0, 2, 6).2 > 180, "hueso claro");
    }
}