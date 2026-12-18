//! Biomas del Overworld (mejora 5, 17-dic-2026).
//!
//! Regiones deterministas calculadas con dos campos fBm de baja frecuencia
//! (temperatura y humedad) a partir de la semilla del mundo. Se mantiene una
//! zona de aparición segura (radio 32 alrededor de (96,96)) en Plains para no
//! alterar el spawn clásico ni las pruebas existentes.
//!
//! Cada bioma cambia la capa superficial y la vegetación del generador:
//! - **Plains**: hierba/tierra clásica, árboles dispersos, flores y calabazas.
//! - **Forest**: misma superficie que Plains pero con más árboles y setas.
//! - **Desert**: arena (y arena bajo la superficie), cactus, sin árboles/hierba.
//! - **Snowy**: hierba con capa de nieve (SNOW_LAYER), árboles escasos, sin
//!   flores/hierba alta/cactus; agua/lluvia del clima existente.
//! - **Mountains**: superficie de piedra, sin árboles ni plantas.
//! - **Swamp**: hierba oscura (misma hierba del motor), muchos hongos, melones
//!   y árboles; sin flores.
//! - **Mushroom** (Fase 23): islas de micelio con hongos grandes, sin
//!   árboles ni plantas de hierba (wiki Mushroom biome / Mycelium 1.0).

use crate::noise::fbm_2d;
use crate::world::{WORLD_SEED, WORLD_SIZE_X, WORLD_SIZE_Z};

/// Biomas implementados (mejora 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Biome {
    Plains,
    Forest,
    Desert,
    Snowy,
    Mountains,
    Swamp,
    Mushroom,
}

#[allow(dead_code)]
pub const ALL: [Biome; 7] = [
    Biome::Plains,
    Biome::Forest,
    Biome::Desert,
    Biome::Snowy,
    Biome::Mountains,
    Biome::Swamp,
    Biome::Mushroom,
];

/// Radio de la zona de aparición protegida (Plains).
pub const SPAWN_SAFE_RADIUS: i32 = 32;

impl Biome {
    /// Token estable (inglés, minúsculas) para STATE/IA/F3.
    pub fn name(self) -> &'static str {
        match self {
            Biome::Plains => "plains",
            Biome::Forest => "forest",
            Biome::Desert => "desert",
            Biome::Snowy => "snowy",
            Biome::Mountains => "mountains",
            Biome::Swamp => "swamp",
            Biome::Mushroom => "mushroom",
        }
    }

    /// Etiqueta visible en español para F3/menús.
    pub fn label(self) -> &'static str {
        match self {
            Biome::Plains => "Llanura",
            Biome::Forest => "Bosque",
            Biome::Desert => "Desierto",
            Biome::Snowy => "Nevado",
            Biome::Mountains => "Montaña",
            Biome::Swamp => "Pantano",
            Biome::Mushroom => "Islas de hongos",
        }
    }

    pub fn from_token(tok: &str) -> Option<Biome> {
        match crate::ai::normalize_name(tok).as_str() {
            "plains" | "llanura" | "planicie" => Some(Biome::Plains),
            "forest" | "bosque" => Some(Biome::Forest),
            "desert" | "desierto" => Some(Biome::Desert),
            "snowy" | "snow" | "nevado" | "nieve" => Some(Biome::Snowy),
            "mountains" | "mountain" | "montana" | "montaa" => {
                Some(Biome::Mountains)
            }
            "swamp" | "pantano" => Some(Biome::Swamp),
            "mushroom" | "mushroom_island" | "hongos" | "micelio" => Some(Biome::Mushroom),
            _ => None,
        }
    }

    /// ¿La superficie es de arena (desierto)?
    #[inline]
    pub fn is_desert(self) -> bool {
        self == Biome::Desert
    }

    /// ¿La superficie admite plantas de tierra (hierba, flores, cultivos)?
    #[inline]
    pub fn grassy(self) -> bool {
        matches!(self, Biome::Plains | Biome::Forest | Biome::Swamp)
    }

    /// Densidad relativa de árboles por bioma.
    pub fn tree_density(self) -> f32 {
        match self {
            Biome::Forest => 0.026,
            Biome::Swamp => 0.018,
            Biome::Plains => 0.008,
            Biome::Snowy => 0.003,
            Biome::Mountains | Biome::Desert | Biome::Mushroom => 0.0,
        }
    }
}

/// ¿Está (x,z) dentro de la zona protegida del spawn?
#[inline]
pub fn near_spawn(x: i32, z: i32) -> bool {
    let cx = (WORLD_SIZE_X / 2) as i32;
    let cz = (WORLD_SIZE_Z / 2) as i32;
    let dx = x - cx;
    let dz = z - cz;
    dx * dx + dz * dz <= SPAWN_SAFE_RADIUS * SPAWN_SAFE_RADIUS
}

/// Bioma determinista en la columna (x,z).
pub fn biome_at(seed: u32, x: i32, z: i32) -> Biome {
    if near_spawn(x, z) {
        return Biome::Plains;
    }
    // Dos campos suaves independientes (temperatura y humedad).
    let xf = x as f32;
    let zf = z as f32;
    let temp = fbm_2d(xf * 0.009, zf * 0.009, seed ^ 0xB10E_0001, 2, 0.5);
    let humid = fbm_2d(
        xf * 0.011 + 31.7,
        zf * 0.011 - 11.3,
        seed ^ 0xB10E_0002,
        2,
        0.5,
    );
    let base = if temp < 0.48 {
        if humid > 0.42 {
            Biome::Snowy
        } else {
            Biome::Mountains
        }
    } else if temp > 0.66 && humid < 0.42 {
        Biome::Desert
    } else if humid > 0.54 {
        if temp > 0.54 {
            Biome::Swamp
        } else {
            Biome::Forest
        }
    } else if humid > 0.40 {
        Biome::Forest
    } else {
        Biome::Plains
    };
    // Fase 23: islas de hongos raras (campo de baja frecuencia propio)
    // dentro de zonas templadas; no borra montañas/nieve/desierto.
    let mush = fbm_2d(
        xf * 0.018 + 17.3,
        zf * 0.018 - 9.1,
        seed ^ 0xB10E_0003,
        2,
        0.5,
    );
    if mush > 0.75 && matches!(base, Biome::Forest | Biome::Plains | Biome::Swamp) {
        Biome::Mushroom
    } else {
        base
    }
}

/// Bioma del Overworld para la semilla por defecto (útil en tests).
#[allow(dead_code)]
pub fn default_biome_at(x: i32, z: i32) -> Biome {
    biome_at(WORLD_SEED, x, z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_es_llanura_y_determinista() {
        assert_eq!(biome_at(1337, 96, 96), Biome::Plains);
        assert_eq!(biome_at(1337, 96, 70), Biome::Plains);
        for (x, z) in [(10, 10), (170, 20), (40, 160), (180, 180)] {
            assert_eq!(biome_at(1337, x, z), biome_at(1337, x, z));
        }
        assert_eq!(Biome::from_token("desert"), Some(Biome::Desert));
        assert_eq!(Biome::from_token("Montaña"), Some(Biome::Mountains));
        assert_eq!(Biome::from_token("bosque"), Some(Biome::Forest));
        assert_eq!(Biome::from_token("???"), None);
    }

    #[test]
    fn todos_los_biomas_aparecen_en_el_mundo() {
        // Muestreo amplio del Overworld por defecto (192x192).
        let mut counts = [0usize; 7];
        let mut x = 0;
        while x < WORLD_SIZE_X as i32 {
            let mut z = 0;
            while z < WORLD_SIZE_Z as i32 {
                let b = default_biome_at(x, z);
                let i = ALL.iter().position(|&q| q == b).unwrap();
                counts[i] += 1;
                z += 1;
            }
            x += 1;
        }
        for (i, b) in ALL.iter().enumerate() {
            assert!(
                counts[i] > 20,
                "bioma {:?} casi ausente: {} celdas (conteos {:?})",
                b,
                counts[i],
                counts
            );
        }
        // El spawn protegido es Plains y hay
 
        // suficiente diversidad lejos de él.
        assert_eq!(default_biome_at(96, 96), Biome::Plains);
    }

    #[test]
    fn propiedades_por_bioma() {
        assert!(Biome::Desert.is_desert());
        assert!(!Biome::Plains.is_desert());
        assert!(Biome::Plains.grassy());
        assert!(!Biome::Desert.grassy());
        assert!(!Biome::Snowy.grassy());
        assert_eq!(Biome::Forest.tree_density() > Biome::Plains.tree_density(), true);
        assert_eq!(Biome::Desert.tree_density(), 0.0);
        assert_eq!(Biome::Plains.name(), "plains");
        assert_eq!(Biome::Plains.label(), "Llanura");
    }
}
