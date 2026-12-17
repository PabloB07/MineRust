//! Ruido determinista para generación de terreno y colocación de objetos.
//! Implementación propia (sin dependencias) de ruido de valor + fBm y un hash
//! entero estable para dispersar minerales y árboles de forma reproducible.

/// Hash entero estable 2D->32 bits (mezcla de coordenadas con una semilla).
#[inline]
pub fn hash2(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (z as u32).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^= h >> 13;
    h = h.wrapping_mul(0x9e37_79b1);
    h ^= h >> 16;
    h
}

/// Hash entero estable 3D->32 bits.
#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ (z as u32).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^= h >> 13;
    h = h.wrapping_mul(0x9e37_79b1);
    h ^= h >> 16;
    h
}

/// Hash 2D -> float en [0, 1).
#[inline]
pub fn hash2_f(x: i32, z: i32, seed: u32) -> f32 {
    (hash2(x, z, seed) >> 8) as f32 / ((1u32 << 24) as f32)
}

/// Hash 3D -> float en [0, 1).
#[inline]
pub fn hash3_f(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    (hash3(x, y, z, seed) >> 8) as f32 / ((1u32 << 24) as f32)
}

/// Interpolación lineal.
#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Función de suavizado (smoothstep) para interpolar ruido de valor.
#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Ruido de valor 2D en [0,1).
pub fn value_noise_2d(x: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor() as i32;
    let z0 = z.floor() as i32;
    let fx = x - x0 as f32;
    let fz = z - z0 as f32;

    let v00 = hash2_f(x0, z0, seed);
    let v10 = hash2_f(x0 + 1, z0, seed);
    let v01 = hash2_f(x0, z0 + 1, seed);
    let v11 = hash2_f(x0 + 1, z0 + 1, seed);

    let sx = smooth(fx);
    let sz = smooth(fz);

    let top = lerp(v00, v10, sx);
    let bottom = lerp(v01, v11, sx);
    lerp(top, bottom, sz)
}

/// Ruido de valor 3D en [0,1) (útil para cuevas si se desea).
pub fn value_noise_3d(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let z0 = z.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let fz = z - z0 as f32;

    let c000 = hash3_f(x0, y0, z0, seed);
    let c100 = hash3_f(x0 + 1, y0, z0, seed);
    let c010 = hash3_f(x0, y0 + 1, z0, seed);
    let c110 = hash3_f(x0 + 1, y0 + 1, z0, seed);
    let c001 = hash3_f(x0, y0, z0 + 1, seed);
    let c101 = hash3_f(x0 + 1, y0, z0 + 1, seed);
    let c011 = hash3_f(x0, y0 + 1, z0 + 1, seed);
    let c111 = hash3_f(x0 + 1, y0 + 1, z0 + 1, seed);

    let sx = smooth(fx);
    let sy = smooth(fy);
    let sz = smooth(fz);

    let c00 = lerp(c000, c100, sx);
    let c10 = lerp(c010, c110, sx);
    let c01 = lerp(c001, c101, sx);
    let c11 = lerp(c011, c111, sx);

    let c0 = lerp(c00, c10, sy);
    let c1 = lerp(c01, c11, sy);
    lerp(c0, c1, sz)
}

/// Fractal Brownian Motion (suma de octavas de ruido de valor) en [0,1).
pub fn fbm_2d(x: f32, z: f32, seed: u32, octaves: usize, persistence: f32) -> f32 {
    let mut total = 0.0f32;
    let mut amplitude = 1.0f32;
    let mut frequency = 1.0f32;
    let mut max_amplitude = 0.0f32;

    for i in 0..octaves {
        total += value_noise_2d(x * frequency, z * frequency, seed.wrapping_add(i as u32))
            * amplitude;
        max_amplitude += amplitude;
        amplitude *= persistence;
        frequency *= 2.0;
    }

    if max_amplitude > 0.0 {
        total / max_amplitude
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_deterministic() {
        assert_eq!(hash2(3, 7, 42), hash2(3, 7, 42));
        assert_ne!(hash2(3, 7, 42), hash2(4, 7, 42));
        assert_eq!(hash3(1, 2, 3, 9), hash3(1, 2, 3, 9));
    }

    #[test]
    fn noise_in_unit_range() {
        for i in 0..1000 {
            let x = (i as f32) * 0.37;
            let z = (i as f32) * 0.71;
            let v = value_noise_2d(x, z, 123);
            assert!(v >= 0.0 && v < 1.0, "value {} out of range", v);
            let f = fbm_2d(x, z, 123, 4, 0.5);
            assert!(f >= 0.0 && f <= 1.0, "fbm {} out of range", f);
            let v3 = value_noise_3d(x, z, x * 0.5, 123);
            assert!(v3 >= 0.0 && v3 < 1.0, "value3d {} out of range", v3);
        }
    }

    #[test]
    fn noise_is_smooth() {
        // Puntos muy cercanos deben tener valores similares.
        let a = value_noise_2d(10.0, 10.0, 7);
        let b = value_noise_2d(10.001, 10.0, 7);
        assert!((a - b).abs() < 0.01);
    }
}