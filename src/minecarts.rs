//! Fase 12B — Raíles y vagonetas (wiki 2011: Rail, Powered Rail,
//! Detector Rail, Minecart, Minecart with Furnace).
//!
//! Módulo de LÓGICA PURA (sin OpenGL) igual que `redstone.rs`: la forma
//! del raíl, la física de las vagonetas y el gestor de entidades.
//!
//! Modelo de forma (fiel a 1.0, donde el raíl NO llevaba data value de
//! forma): un raíl conecta con
//! - raíles HORIZONTALES vecinos (misma altura) -> recta/curva/cruce;
//! - raíles en diagonal a +1 o −1 de altura -> pendiente (rampa).
//! La celda "sube hacia d" si hay un raíl en `pos + d + (0,1,0)`.
//!
//! Física (wiki Minecart/Powered Rail):
//! - límite de 8 m/s POR AXE (en diagonal ~11.3);
//! - raíl propulsado ENCENDIDO acelera (0.9 m/s por tick ≈ 18 m/s²);
//! - raíl propulsado APAGADO frena fuerte y SUJETA en pendiente;
//! - raíl normal: fricción suave (la vagoneta roda largos tramos);
//! - fuera de la vía: deceleración fuerte (1-2 bloques) y luego la
//!   vagoneta vuelve a la vía más cercana ("snap back to tracks");
//! - las pendiente aplican gravedad a lo largo de la rampa (45°);
//! - las vagonetas se DETIENEN al chocar con otra / ítems / mobs; la
//!   vagoneta con horno con combustible EMPUJA las demás (trenes).
//!
//! Simplificaciones documentadas (scope 1.0):
//! - el enrutado en cruces prefiere seguir recto y, si no, elige
//!   "sur antes que oeste" (fiel en espíritu a las reglas wiki de
//!   intersección/pendiente);
//! - el "momentum" acumulado del raíl propulsado (rendimientos
//!   decrecientes, launchpads de 80 bloques) se aproxima con
//!   aceleración constante hasta el límite de 8 m/s;
//! - la vagoneta con horno NO se puede montar... SÍ se puede (wiki: es
//!   montable como la normal); lo que NO se puede es empujarla a mano
//!   cuando tiene combustible (se ignora: siempre se puede empujar).

use macroquad::math::{vec3, Vec3};

use crate::blocks;
use crate::world::World;

/// Dirección horizontal: 0=+X, 1=−X, 2=+Z, 3=−Z (misma convención que
/// los repetidores de redstone).
pub const DIR_XZ: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// Dirección opuesta (0↔1, 2↔3).
#[inline]
pub fn rev_dir(d: usize) -> usize {
    d ^ 1
}

/// Vector unitario de movimiento `(dir, dy)` con dy ∈ {−1, 0, +1}
/// (pendiente). Normalizado: una rampa 45° tiene |y| = 1/√2.
pub fn move_heading(dir: usize, dy: i32) -> Vec3 {
    let (dx, dz) = DIR_XZ[dir];
    let len = if dy == 0 {
        1.0
    } else {
        (2f32).sqrt()
    };
    vec3(dx as f32 / len, dy as f32 / len, dz as f32 / len)
}

/// La dirección horizontal `dir` de un heading normalizado.
#[inline]
pub fn heading_dir(h: Vec3) -> usize {
    if h.x.abs() > h.z.abs() {
        if h.x > 0.0 {
            0
        } else {
            1
        }
    } else if h.z > 0.0 {
        2
    } else {
        3
    }
}

/// La componente Y de un movimiento: −1 (baja), 0 (llano), +1 (sube).
#[inline]
pub fn heading_dy(h: Vec3) -> i32 {
    if h.y > 0.25 {
        1
    } else if h.y < -0.25 {
        -1
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// Forma del raíl
// ---------------------------------------------------------------------------

/// Forma de un raíl según sus vecinos: brazos horizontales (misma altura)
/// y pendientes (diagonales a ±1). El mallado y la física la comparten.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct RailShape {
    /// Raíl horizontal vecino hacia `dir` (misma y).
    pub horiz: [bool; 4],
    /// Raíl hacia `dir` a +1 de altura: esta celda SUBE hacia `dir`.
    pub up: [bool; 4],
    /// Raíl hacia `dir` a −1 de altura: esta celda BAJA hacia `dir`.
    pub down: [bool; 4],
}

impl RailShape {
    /// ¿Hay ALGUNA conexión (brazo o pendiente)?
    pub fn any(&self) -> bool {
        self.horiz.iter().any(|&h| h) || self.up.iter().any(|&u| u) || self.down.iter().any(|&d| d)
    }

    /// ¿Conecta el movimiento `(dir, dy)`?
    pub fn connects(&self, dir: usize, dy: i32) -> bool {
        if dy > 0 {
            self.up[dir]
        } else if dy < 0 {
            self.down[dir]
        } else {
            self.horiz[dir]
        }
    }

    /// Todas las conexiones como `(dir, dy)`.
    pub fn connections(&self) -> Vec<(usize, i32)> {
        let mut out = Vec::with_capacity(12);
        for d in 0..4 {
            if self.horiz[d] {
                out.push((d, 0));
            }
            if self.up[d] {
                out.push((d, 1));
            }
            if self.down[d] {
                out.push((d, -1));
            }
        }
        out
    }
}

/// Forma del raíl en `pos` según sus vecinos (función pura sobre el
/// mundo). La usa el mallado (`meshing.rs`) y la física.
pub fn rail_shape(world: &World, pos: (i32, i32, i32)) -> RailShape {
    let mut s = RailShape::default();
    for d in 0..4 {
        let (dx, dz) = DIR_XZ[d];
        s.horiz[d] = blocks::is_rail(world.get(pos.0 + dx, pos.1, pos.2 + dz));
        s.up[d] = blocks::is_rail(world.get(pos.0 + dx, pos.1 + 1, pos.2 + dz));
        s.down[d] = blocks::is_rail(world.get(pos.0 + dx, pos.1 - 1, pos.2 + dz));
    }
    s
}

/// Prioridad de salida en una bifurcación (simplificación documentada):
/// seguir recto si se puede; si no, SUR (+Z) antes que OESTE (−X), luego
/// Este y Norte. Fiel en espíritu a las reglas wiki de cruce/pendiente.
fn exit_priority(dir: usize, dy: i32) -> i32 {
    // Menor = preferido.
    if dy != 0 {
        // Las pendientes siguen su dirección (no hay bifurcación real).
        0
    } else {
        match dir {
            2 => 1, // +Z (sur)
            1 => 2, // −X (oeste)
            0 => 3, // +X (este)
            _ => 4, // −Z (norte)
        }
    }
}

/// Elige la salida de una celda dado el movimiento de entrada `(dir, dy)`
/// (el vector por el que la vagoneta ENTRÓ a la celda). Devuelve la
/// salida preferida o None si la celda no tiene conexiones. Reglas:
/// - nunca se vuelve atrás salvo en MUERTE (callejón sin salida);
/// - si se puede seguir recto, se sigue recto;
/// - si no, se aplica la prioridad de bifurcación.
pub fn route_exit(shape: &RailShape, in_dir: usize, in_dy: i32) -> Option<(usize, i32)> {
    let back = (rev_dir(in_dir), -in_dy);
    let conns = shape.connections();
    if conns.is_empty() {
        return None;
    }
    // Excluye la vuelta (de donde viene), salvo que sea la ÚNICA opción.
    let mut exits: Vec<(usize, i32)> = conns
        .iter()
        .copied()
        .filter(|&(d, dy)| (d, dy) != back)
        .collect();
    if exits.is_empty() {
        // Muerte: solo cabe dar la vuelta.
        return conns.iter().copied().find(|&(d, dy)| (d, dy) == back);
    }
    // Seguir recto si existe.
    if let Some(&straight) = exits.iter().find(|&&(d, dy)| d == in_dir && dy == in_dy) {
        return Some(straight);
    }
    // Pendiente entrante: si la celda destino también tiene pendiente en
    // la misma dirección horizontal, se prefiere (subir/bajar la rampa).
    exits.sort_by_key(|&(d, dy)| {
        let same_axis = d == in_dir;
        (if same_axis { 0 } else { 1 }, exit_priority(d, dy))
    });
    exits.first().copied()
}

// ---------------------------------------------------------------------------
// Constantes de física
// ---------------------------------------------------------------------------

/// Límite de velocidad (wiki Minecart: "maximum speed ... 8 m/s per
/// axis"; en diagonal ~11.3 sale natural de limitar cada eje).
pub const MAX_SPEED: f32 = 8.0;
/// Aceleración del raíl propulsado encendido (wiki Powered Rail: 0.9
/// m/s por tick = 18 m/s²).
pub const BOOST_ACCEL: f32 = 18.0;
/// Frenado del raíl propulsado APAGADO (wiki: "strong enough to bring a
/// moving minecart to a complete stop, or to hold ... on a slope").
pub const BRAKE_DECEL: f32 = 48.0;
/// Fricción suave del raíl normal (la vagoneta roda largos tramos).
pub const RAIL_FRICTION: f32 = 0.6;
/// Fricción FUERTE fuera de la vía (wiki: se detiene en 1-2 bloques).
pub const OFFTRACK_FRICTION: f32 = 30.0;
/// Gravedad (la misma del jugador; wiki Physics).
pub const GRAVITY: f32 = 32.0;
/// Componente de gravedad a lo largo de una rampa 45°: G/√2 ≈ 22.6.
pub const SLOPE_ACCEL: f32 = GRAVITY * std::f32::consts::FRAC_1_SQRT_2;
/// Ticks de combustible por carbón (wiki Minecart with Furnace:
/// "1 coal ... lasts for approximately 4 minutes" = 4800 ticks).
pub const FUEL_TICKS_PER_COAL: u32 = 4800;
/// Semiancho de la caja de la vagoneta (wiki: "about 1x1 in size").
pub const CART_HALF: f32 = 0.49;
/// Alto de la caja de la vagoneta.
pub const CART_HEIGHT: f32 = 0.7;
/// Radio (Chebyshev) de búsqueda para "volver a la vía" (wiki: decelera
/// 1-2 bloques y vuelve a los raíles).
pub const SNAP_RADIUS: i32 = 2;
/// Umbral de velocidad por debajo del cual se busca la vía más cercana.
pub const SNAP_SPEED: f32 = 0.4;
/// Impulso por segundo que el jugador imprime al empujar una vagoneta
/// (caminar contra ella la acelera; wiki Minecart: se empuja andando).
pub const PUSH_ACCEL: f32 = 6.0;

// ---------------------------------------------------------------------------
// Vagonetas
// ---------------------------------------------------------------------------

/// Tipo de vagoneta (wiki Minecart data=328 / Minecart with Furnace
/// data=343 / Minecart with Chest data=342, Fase 12C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartKind {
    Empty,
    Furnace,
    /// Vagoneta con cofre (wiki Minecart with Chest, "Storage
    /// Minecart"): 27 ranuras de almacenamiento. NO se puede montar
    /// ("they cannot be ridden in"); el clic derecho abre su GUI.
    Chest,
}

impl CartKind {
    pub fn as_u8(self) -> u8 {
        match self {
            CartKind::Empty => 0,
            CartKind::Furnace => 1,
            CartKind::Chest => 2,
        }
    }
    pub fn from_u8(v: u8) -> CartKind {
        match v {
            1 => CartKind::Furnace,
            2 => CartKind::Chest,
            _ => CartKind::Empty,
        }
    }
}

/// Una vagoneta. `pos` = centro de la BASE (el fondo roza la superficie
/// del raíl: en celda llana `pos.y == celda.y` exacto).
#[derive(Clone, Debug)]
pub struct Cart {
    pub id: u32,
    pub kind: CartKind,
    pub pos: Vec3,
    /// Velocidad 3D real (m/s). En vía: `vel == heading * speed`.
    pub vel: Vec3,
    /// Dirección unitaria de marcha (una de las conexiones del raíl).
    pub heading: Vec3,
    /// Velocidad con signo a lo largo de `heading` (+ = hacia delante).
    pub speed: f32,
    /// Celda de RAÍL actual (la que soporta la vagoneta). Fuera de vía
    /// se mantiene la última (referencia de "volver a la vía").
    pub cell: (i32, i32, i32),
    /// Combustible restante en ticks (solo vagoneta con horno).
    pub fuel: u32,
    /// El jugador la está montando (wiki Minecart: "ride").
    pub rider: bool,
    /// Fase 13C (wiki The Nether — "a second map"): la dimensión donde
    /// nació la vagoneta ([`crate::world::Dim`]). Las vagonetas de la
    /// OTRA dimensión se congelan (no se tickuean, no interfieren). Se
    /// persiste (save.rs v13: 0/1/2); los legacy migran con Overworld.
    pub dim: crate::world::Dim,
    /// Contenido del cofre (27 ranuras; wiki Minecart with Chest, Fase
    /// 12C). Solo significativo en [`CartKind::Chest`]; vacío en el
    /// resto. La física es idéntica a la de una vagoneta vacía
    /// "regardless of the content stored inside them".
    pub chest_slots: crate::chest::ChestSlots,
}

/// Forma serializable de una vagoneta (save.rs v9; el jugador montado NO
/// se persiste — wiki: al guardar, la vagoneta se queda en la vía).
#[derive(Clone, Debug)]
pub struct SavedCart {
    pub pos: Vec3,
    pub heading: Vec3,
    pub speed: f32,
    pub cell: (i32, i32, i32),
    pub kind: CartKind,
    pub fuel: u32,
    /// Fase 13C/14A: dimensión de la vagoneta (save.rs v13: 0/1/2).
    /// Los guardados legacy migran con Overworld.
    pub dim: crate::world::Dim,
}

impl Cart {
    pub fn to_saved(&self) -> SavedCart {
        SavedCart {
            pos: self.pos,
            heading: self.heading,
            speed: self.speed,
            cell: self.cell,
            kind: self.kind,
            fuel: self.fuel,
            dim: self.dim,
        }
    }

    fn from_saved(s: SavedCart, id: u32) -> Cart {
        Cart {
            id,
            kind: s.kind,
            pos: s.pos,
            vel: vec3(
                s.heading.x * s.speed,
                s.heading.y * s.speed,
                s.heading.z * s.speed,
            ),
            heading: s.heading,
            speed: s.speed,
            cell: s.cell,
            fuel: s.fuel,
            rider: false,
            dim: s.dim,
            // El contenido de cofre se aplica aparte (save.rs v10:
            // `apply_chest_slot_sets`); el registro v9 no lo traía.
            chest_slots: crate::chest::empty(),
        }
    }

    /// ¿La vagoneta está sobre raíl? (la celda `cell` contiene un raíl)
    pub fn on_track(&self, world: &World) -> bool {
        blocks::is_rail(world.get(self.cell.0, self.cell.1, self.cell.2))
    }

    /// Caja AABB [min, max] para raycast y colisiones.
    pub fn aabb(&self) -> (Vec3, Vec3) {
        (
            vec3(self.pos.x - CART_HALF, self.pos.y, self.pos.z - CART_HALF),
            vec3(self.pos.x + CART_HALF, self.pos.y + CART_HEIGHT, self.pos.z + CART_HALF),
        )
    }

    /// ¿El punto/pieza `p` (posición de pies/centro) ocupa la MISMA celda
    /// que la vagoneta? (wiki: las vagonetas se detienen al chocar con
    /// ítems y mobs).
    fn shares_cell_with(&self, p: Vec3) -> bool {
        (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) == self.cell
    }
}

/// Gestor de vagonetas (mismo patrón que `MobManager`/`DropManager`:
/// vive FUERA de `World` en `Boot`).
pub struct CartManager {
    pub carts: Vec<Cart>,
    next_id: u32,
    /// Fase 13C: dimensión ACTUAL del jugador (la etiqueta que reciben las
    /// vagonetas nuevas). Lo sincroniza main.rs al cambiar de dimensión,
    /// al cargar y al crear un mundo.
    pub dim: crate::world::Dim,
}

impl CartManager {
    pub fn new() -> CartManager {
        CartManager {
            carts: Vec::new(),
            next_id: 1,
            dim: crate::world::Dim::Overworld,
        }
    }

    pub fn len(&self) -> usize {
        self.carts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.carts.is_empty()
    }

    /// Suelta una vagoneta en la celda de raíl `cell` (centro de la celda).
    pub fn spawn(&mut self, cell: (i32, i32, i32), kind: CartKind) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.carts.push(Cart {
            id,
            kind,
            pos: vec3(cell.0 as f32 + 0.5, cell.1 as f32, cell.2 as f32 + 0.5),
            vel: vec3(0.0, 0.0, 0.0),
            heading: vec3(1.0, 0.0, 0.0),
            speed: 0.0,
            cell,
            fuel: 0,
            rider: false,
            dim: self.dim,
            chest_slots: crate::chest::empty(),
        });
        id
    }

    pub fn find(&self, id: u32) -> Option<usize> {
        self.carts.iter().position(|c| c.id == id)
    }

    pub fn get(&self, id: u32) -> Option<&Cart> {
        self.carts.iter().find(|c| c.id == id)
    }

    pub fn remove(&mut self, id: u32) -> Option<Cart> {
        if let Some(i) = self.find(id) {
            Some(self.carts.remove(i))
        } else {
            None
        }
    }

    /// Posiciones de todas las vagonetas (para la redstone: raíles de
    /// detector).
    pub fn positions(&self) -> Vec<Vec3> {
        // Fase 13C: solo las vagonetas de la dimensión activa (los
        // raíles de detector del mundo activo no deben ver las de la
        // otra dimensión).
        self.carts
            .iter()
            .filter(|c| c.dim == self.dim)
            .map(|c| c.pos)
            .collect()
    }

    /// Estado serializable para `save_world` (v9).
    pub fn to_saved(&self) -> Vec<SavedCart> {
        self.carts.iter().map(|c| c.to_saved()).collect()
    }

    /// Contenido de cofre de cada vagoneta, en el MISMO orden que
    /// `to_saved()` (save.rs v10, Fase 12C: sección aparte para no
    /// romper el registro de vagonetas v9).
    pub fn chest_slot_sets(&self) -> Vec<crate::chest::ChestSlots> {
        self.carts.iter().map(|c| c.chest_slots).collect()
    }

    /// Aplica contenidos de cofre guardados (save.rs v10) a las
    /// vagonetas en orden; si hay más vagonetas que conjuntos, las
    /// sobrantes quedan vacías.
    pub fn apply_chest_slot_sets(&mut self, sets: Vec<crate::chest::ChestSlots>) {
        for (c, set) in self.carts.iter_mut().zip(sets) {
            c.chest_slots = set;
        }
    }

    /// Reconstruye el gestor desde el guardado (save.rs v9).
    pub fn from_saved(list: Vec<SavedCart>) -> CartManager {
        let mut mgr = CartManager::new();
        for s in list {
            let id = mgr.next_id;
            mgr.next_id += 1;
            mgr.carts.push(Cart::from_saved(s, id));
        }
        mgr
    }

    /// Raycast del jugador contra las cajas de las vagonetas (wiki
    /// Minecart: clic derecho para montar/subirse al raíl). Devuelve
    /// (id, distancia) de la MÁS CERCANA dentro de `max_dist`. Fase 13C:
    /// solo las vagonetas de la dimensión activa son interactivas.
    pub fn raycast_carts(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(u32, f32)> {
        let mut best: Option<(u32, f32)> = None;
        for c in &self.carts {
            if c.dim != self.dim {
                continue;
            }
            let (min, max) = c.aabb();
            if let Some(t) = crate::mobs::ray_aabb(origin, dir, min, max) {
                if t <= max_dist && best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((c.id, t));
                }
            }
        }
        best
    }

    /// Avanza la física un paso `dt` (llamado a 20 Hz desde main.rs).
    /// `obstacles` = posiciones de mobs e ítems tirados (las vagonetas se
    /// detienen al chocar con ellos; wiki Minecart). El jugador MONTADO
    /// se excluye por callers.
    pub fn tick(&mut self, world: &World, dt: f32, obstacles: &[Vec3]) {
        // Paso 1: física individual (vía/fuera de vía, fuerzas,
        // integración). Fase 13C: las vagonetas de la OTRA dimensión se
        // congelan (wiki The Nether — "a second map").
        for i in 0..self.carts.len() {
            if self.carts[i].dim != self.dim {
                continue;
            }
            self.step_cart(world, i, dt);
        }
        // Paso 2: colisiones entre vagonetas (paradas; el horno empuja).
        self.resolve_cart_collisions();
        // Paso 3: obstáculos (ítems/mobs en la celda -> parada).
        for i in 0..self.carts.len() {
            let c = &self.carts[i];
            if c.dim != self.dim {
                continue;
            }
            if c.speed.abs() > 0.05
                && obstacles.iter().any(|o| c.shares_cell_with(*o))
            {
                self.carts[i].speed = 0.0;
                self.carts[i].vel = vec3(0.0, 0.0, 0.0);
            }
        }
    }

    /// Física de UNA vagoneta (índice `i`).
    fn step_cart(&mut self, world: &World, i: usize, dt: f32) {
        let on_track = self.carts[i].on_track(world);
        if on_track {
            self.step_on_track(world, i, dt);
        } else {
            self.step_off_track(world, i, dt);
        }
    }

    /// Física en vía: enrutado, fuerzas del raíl, gravedad de rampa e
    /// integración con transición de celda.
    fn step_on_track(&mut self, world: &World, i: usize, dt: f32) {
        let cell = self.carts[i].cell;
        let shape = rail_shape(world, cell);
        let in_dir = heading_dir(self.carts[i].heading);
        let in_dy = heading_dy(self.carts[i].heading);

        // 1) Valida/enrutiza el heading contra la forma de la celda.
        if !shape.connects(in_dir, in_dy) {
            // El heading actual ya no es válido (la forma cambió): rota.
            if let Some((d, dy)) = route_exit(&shape, in_dir, in_dy) {
                self.carts[i].heading = move_heading(d, dy);
            }
        }

        // 2) Velocidad actual con signo.
        let mut speed = self.carts[i].speed;
        let heading = self.carts[i].heading;
        let kind = self.carts[i].kind;
        let mut fuel = self.carts[i].fuel;
        let rail_id = world.get(cell.0, cell.1, cell.2);

        // 3) Gravedad a lo largo de la rampa (componente del peso sobre
        // el heading): acelera bajando, frena subiendo. Se aplica ANTES
        // de las fuerzas del raíl para que el freno del raíl propulsado
        // APAGADO pueda contrarrestarla y sujetar la vagoneta (wiki
        // Powered Rail: "hold a minecart in place on a slope").
        let dy = heading_dy(heading);
        if dy != 0 {
            // heading.y = dy/√2; fuerza = −G·heading.y = −dy·G/√2.
            speed -= dy as f32 * SLOPE_ACCEL * dt;
        }

        // 4) Fuerzas a lo largo del heading.
        let powered = blocks::is_powered_rail(rail_id);
        let lit = powered && world.rs.rails_lit.contains(&cell);
        if powered && !lit {
            // Raíl propulsado APAGADO: freno fuerte; en pendiente SUJETA
            // (wiki: "hold a minecart in place on a slope").
            let brake = BRAKE_DECEL * dt;
            if speed.abs() <= brake {
                speed = 0.0;
            } else {
                speed -= speed.signum() * brake;
            }
        } else if lit || (kind == CartKind::Furnace && fuel > 0) {
            // Raíl propulsado ENCENDIDO o motor de carbón: acelera.
            if speed.abs() < MAX_SPEED {
                let dir_sign = if speed.abs() > 0.05 {
                    speed.signum()
                } else {
                    // Parada: wiki Powered Rail regla (1)/(2): acelera en
                    // la dirección libre. Preferencia: el heading actual
                    // si conecta; si no, la primera salida disponible.
                    1.0
                };
                speed += dir_sign * BOOST_ACCEL * dt;
                if speed.abs() > MAX_SPEED {
                    speed = speed.signum() * MAX_SPEED;
                }
                // Parada sobre raíl encendido: elige dirección si el
                // heading no conecta (regla wiki del bloque sólido al
                // lado: la dirección libre).
                if speed.abs() <= BOOST_ACCEL * dt + 0.01 && !shape.connects(in_dir, in_dy) {
                    if let Some((d, dy)) = route_exit(&shape, in_dir, in_dy) {
                        self.carts[i].heading = move_heading(d, dy);
                    }
                }
            }
            if kind == CartKind::Furnace && fuel > 0 {
                // El horno consume 1 tick de combustible por tick.
                fuel -= 1;
            }
        } else {
            // Raíl normal / detector: fricción suave.
            let fr = RAIL_FRICTION * dt;
            if speed.abs() <= fr {
                speed = 0.0;
            } else {
                speed -= speed.signum() * fr;
            }
        }

        // 5) Integración y transición de celda.
        let heading = self.carts[i].heading;
        let dx = heading.x * speed * dt;
        let dz = heading.z * speed * dt;
        let mut pos = self.carts[i].pos;
        pos.x += dx;
        pos.z += dz;
        if dy != 0 {
            pos.y += heading.y * speed * dt;
        }

        // Solo el cruce de FRONTERA horizontal cuenta como entrada a otra
        // celda (en rampa, la celda destino está a cell.1 + dy; si no se
        // comparara solo lo horizontal, la propia pendiente dispararía
        // la transición).
        let nx = pos.x.floor() as i32;
        let nz = pos.z.floor() as i32;
        let entered = nx != cell.0 || nz != cell.2;
        if entered {
            let new_cell = (nx, cell.1 + dy, nz);
            // La celda destino tiene raíl -> transición + enrutado.
            let dest_id = world.get(new_cell.0, new_cell.1, new_cell.2);
            if blocks::is_rail(dest_id) {
                let new_shape = rail_shape(world, new_cell);
                let h = self.carts[i].heading;
                if let Some((d, dyy)) = route_exit(&new_shape, heading_dir(h), heading_dy(h)) {
                    self.carts[i].heading = move_heading(d, dyy);
                }
                self.carts[i].cell = new_cell;
                // Altura de la superficie: al entrar en la celda nueva la
                // vagoneta se asienta al plano de su superficie (llana o
                // el alto de la rampa).
                pos.y = new_cell.1 as f32;
            } else {
                // La vía termina: la vagoneta SALE de ella (fuera de vía
                // con la velocidad actual).
                self.carts[i].vel = vec3(
                    self.carts[i].heading.x * speed,
                    if dy != 0 { self.carts[i].heading.y * speed } else { 0.0 },
                    self.carts[i].heading.z * speed,
                );
                self.carts[i].speed = 0.0;
                self.carts[i].pos = pos;
                return;
            }
        }

        self.carts[i].speed = speed;
        self.carts[i].vel = vec3(
            self.carts[i].heading.x * speed,
            if dy != 0 { self.carts[i].heading.y * speed } else { 0.0 },
            self.carts[i].heading.z * speed,
        );
        self.carts[i].pos = pos;
        self.carts[i].fuel = fuel;
    }

    /// Física FUERA de vía: gravedad + fricción fuerte; al aterrizar
    /// busca la vía más cercana (radio `SNAP_RADIUS`) y vuelve a ella
    /// (wiki Minecart: "decelerates rapidly ... then snaps back").
    fn step_off_track(&mut self, world: &World, i: usize, dt: f32) {
        let mut vel = self.carts[i].vel;
        let mut pos = self.carts[i].pos;

        // Gravedad.
        vel.y -= GRAVITY * dt;
        // Fricción fuerte horizontal (se detiene en 1-2 bloques).
        let hl = (vel.x * vel.x + vel.z * vel.z).sqrt();
        if hl > 0.0 {
            let drop = (OFFTRACK_FRICTION * dt).min(hl);
            let k = (hl - drop) / hl;
            vel.x *= k;
            vel.z *= k;
        }
        pos.x += vel.x * dt;
        pos.y += vel.y * dt;
        pos.z += vel.z * dt;

        // Aterrizaje: si la celda de los pies es sólida, sube al tope de
        // la pila (anti-tunelización: se barre hacia arriba).
        let fx = pos.x.floor() as i32;
        let fz = pos.z.floor() as i32;
        let fy = pos.y.floor() as i32;
        if fy > 0 && blocks::is_solid(world.get(fx, fy, fz)) {
            let mut ty = fy;
            while ty < crate::world::WORLD_HEIGHT as i32 && blocks::is_solid(world.get(fx, ty, fz))
            {
                ty += 1;
            }
            pos.y = ty as f32;
            vel.y = 0.0;
        } else if pos.y <= 0.0 {
            // Fondo del mundo: base de bedrock implícita.
            pos.y = 1.0;
            vel.y = 0.0;
        }

        let landed = vel.y == 0.0;
        let slow = (vel.x * vel.x + vel.z * vel.z).sqrt() < SNAP_SPEED;

        // ¿Vía debajo inmediata? (la celda de los pies ES la celda de
        // raíl: el raíl no es sólido, así que se comprueba aparte).
        let feet_cell = (fx, pos.y.floor() as i32, fz);
        let mut snap: Option<(i32, i32, i32)> = None;
        if blocks::is_rail(world.get(feet_cell.0, feet_cell.1, feet_cell.2)) {
            snap = Some(feet_cell);
        } else if landed && slow {
            // Búsqueda de la vía más cercana (radio SNAP_RADIUS).
            'outer: for r in 1..=SNAP_RADIUS {
                for dx in -r..=r {
                    for dz in -r..=r {
                        if dx.abs() != r && dz.abs() != r {
                            continue; // solo el anillo r
                        }
                        for dy in -1..=1 {
                            let c = (fx + dx, feet_cell.1 + dy, fz + dz);
                            if blocks::is_rail(
                                world.get(c.0, c.1, c.2),
                            ) {
                                snap = Some(c);
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }

        self.carts[i].pos = pos;
        self.carts[i].vel = vel;
        self.carts[i].speed = 0.0;
        if let Some(c) = snap {
            // Snap a la vía: centro de la celda, velocidad 0, heading
            // hacia la dirección de la última marcha (si conecta).
            let shape = rail_shape(world, c);
            let prev_dir = heading_dir(self.carts[i].heading);
            let prev_dy = heading_dy(self.carts[i].heading);
            let heading = if shape.connects(prev_dir, prev_dy) {
                self.carts[i].heading
            } else {
                route_exit(&shape, prev_dir, prev_dy)
                    .map_or(self.carts[i].heading, |(d, dy)| move_heading(d, dy))
            };
            self.carts[i].cell = c;
            self.carts[i].pos = vec3(c.0 as f32 + 0.5, c.1 as f32, c.2 as f32 + 0.5);
            self.carts[i].heading = heading;
            self.carts[i].vel = vec3(0.0, 0.0, 0.0);
        }
    }

    /// Colisiones entre vagonetas: la que choca DETRÁS se detiene; la
    /// vagoneta con horno con combustible EMPUJA a la de delante (trenes;
    /// wiki Minecart with Furnace: "pushes other minecarts").
    fn resolve_cart_collisions(&mut self) {
        let n = self.carts.len();
        for i in 0..n {
            // Fase 13C: solo colisionan las vagonetas de la dimensión
            // activa (las de la otra están congeladas).
            if self.carts[i].dim != self.dim {
                continue;
            }
            for j in 0..n {
                if i == j || self.carts[j].dim != self.dim {
                    continue;
                }
                let (si, ki, fi, hi) = {
                    let c = &self.carts[i];
                    (c.speed, c.kind, c.fuel, c.heading)
                };
                let cj = &self.carts[j];
                // ¿j está DELANTE de i (en la dirección de marcha de i)
                // y a poca distancia?
                let dx = cj.pos.x - self.carts[i].pos.x;
                let dz = cj.pos.z - self.carts[i].pos.z;
                let dy = (cj.pos.y - self.carts[i].pos.y).abs();
                let ahead = dx * hi.x + dz * hi.z;
                let dist2 = dx * dx + dz * dz;
                if dy < CART_HEIGHT
                    && si > 0.1
                    && ahead > 0.0
                    && ahead < CART_HALF * 2.0 + 0.2
                    && dist2 < (CART_HALF * 2.0 + 0.2).powi(2)
                {
                    if ki == CartKind::Furnace && fi > 0 {
                        // El horno empuja: la vagoneta de delante hereda
                        // la velocidad (tren).
                        if self.carts[j].speed < si {
                            self.carts[j].speed = si;
                        }
                    } else {
                        // Choque normal: la que choca se detiene.
                        self.carts[i].speed = 0.0;
                    }
                }
            }
        }
    }

    /// Empujón del jugador caminando contra la vagoneta (wiki Minecart:
    /// se empuja andando). `push` = componente de la velocidad del
    /// jugador a lo largo del heading de la vagoneta. Lo llama main.rs
    /// cada frame cuando las cajas se solapan.
    pub fn push(&mut self, id: u32, push: f32, dt: f32) {
        if let Some(i) = self.find(id) {
            let s = (self.carts[i].speed + push * PUSH_ACCEL * dt).clamp(-MAX_SPEED, MAX_SPEED);
            self.carts[i].speed = s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mundo de prueba plano: piedra en y0−1 y aire en la caja
    /// [x0..x0+w) × [y0..y0+h) × [z0..z0+w) (mismo patrón que los tests
    /// de redstone).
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

    fn place(world: &mut World, x: i32, y: i32, z: i32, id: u8) {
        world.set(x, y, z, id);
    }

    // -- Forma del raíl ---------------------------------------------------

    #[test]
    fn rail_shape_straight_and_curve() {
        let mut w = flat_room(0, 1, 0, 8, 4);
        // Recta este-oeste en y=1.
        place(&mut w, 2, 1, 2, blocks::RAIL);
        place(&mut w, 3, 1, 2, blocks::RAIL);
        place(&mut w, 4, 1, 2, blocks::RAIL);
        let s = rail_shape(&w, (3, 1, 2));
        assert!(s.horiz[0] && s.horiz[1], "recta E-O conecta");
        assert!(!s.horiz[2] && !s.horiz[3]);
        assert!(!s.any() || s.horiz[0]);

        // Curva: el raíl (4,1,2) también conecta al sur (4,1,3).
        place(&mut w, 4, 1, 3, blocks::RAIL);
        let s = rail_shape(&w, (4, 1, 2));
        assert!(s.horiz[1], "la curva sigue conectando al oeste");
        assert!(s.horiz[2], "la curva conecta al sur");
        let conns = s.connections();
        assert_eq!(conns.len(), 2);
    }

    #[test]
    fn rail_shape_slopes() {
        let mut w = flat_room(0, 1, 0, 8, 6);
        // Pendiente: raíl en (2,1,2) y otro en (3,2,2) (diagonal arriba).
        place(&mut w, 2, 1, 2, blocks::RAIL);
        place(&mut w, 3, 2, 2, blocks::RAIL);
        let low = rail_shape(&w, (2, 1, 2));
        assert!(low.up[0], "la celda baja SUBE hacia +X");
        assert!(!low.horiz[0], "sin brazo horizontal al este");
        let high = rail_shape(&w, (3, 2, 2));
        assert!(high.down[1], "la celda alta BAJA hacia −X");

        // Pendiente descendente desde el punto de vista inverso.
        let mut w2 = flat_room(0, 1, 0, 8, 6);
        place(&mut w2, 2, 2, 2, blocks::RAIL);
        place(&mut w2, 3, 1, 2, blocks::RAIL);
        let top = rail_shape(&w2, (2, 2, 2));
        assert!(top.down[0], "arriba baja hacia +X");
    }

    #[test]
    fn route_exit_prefers_straight_then_south_west() {
        let mut shape = RailShape::default();
        // Cruce: llega desde el oeste (in_dir=1, moviéndose hacia +X...
        // in_dir es la dirección de la MARCHA: +X = 0).
        shape.horiz = [true; 4]; // cruce completo.
        // Entrada hacia el este (0): sigue recto (0).
        assert_eq!(route_exit(&shape, 0, 0), Some((0, 0)));
        // Entrada hacia el sur (2) en una T sin el norte: prefiere el
        // sur... aquí el norte existe; con in_dir=2 la salida recta es 2.
        assert_eq!(route_exit(&shape, 2, 0), Some((2, 0)));
        // T sin recta: llega hacia el este (0), no hay (0,0): elige sur
        // antes que oeste (prioridad wiki-fiel).
        let mut t = RailShape::default();
        t.horiz[2] = true; // +Z
        t.horiz[1] = true; // −X
        t.horiz[3] = true; // −Z
        // in_dir=0 (iba al este, viene del oeste... la vuelta es 1):
        assert_eq!(route_exit(&t, 0, 0), Some((2, 0)), "sur antes que oeste");
        // Muerte (solo la vuelta): la única conexión es hacia el oeste.
        let mut dead = RailShape::default();
        dead.horiz[1] = true;
        assert_eq!(route_exit(&dead, 0, 0), Some((1, 0)), "muerte: vuelta");
        // Callejón sin conexiones: None.
        let empty = RailShape::default();
        assert_eq!(route_exit(&empty, 0, 0), None);
    }

    // -- Física básica ----------------------------------------------------

    #[test]
    fn cart_spawns_centered_on_cell() {
        let _w = flat_room(0, 1, 0, 8, 4);
        let mut mgr = CartManager::new();
        let id = mgr.spawn((3, 1, 3), CartKind::Empty);
        let c = mgr.get(id).unwrap();
        assert_eq!(c.pos, vec3(3.5, 1.0, 3.5));
        assert!(!c.rider);
        assert_eq!(c.fuel, 0);
    }

    #[test]
    fn friction_slows_cart_on_normal_rail() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        for x in 1..15 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 1, 2), CartKind::Empty);
        mgr.carts[0].speed = 4.0;
        mgr.carts[0].heading = vec3(1.0, 0.0, 0.0);
        let dt = 1.0 / 20.0;
        for _ in 0..20 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        // Fricción suave: tras 1 s a 4 m/s la vagoneta recorre varios
        // bloques y va más lenta, pero NO se ha detenido.
        assert!(c.speed > 0.0 && c.speed < 4.0, "fricción suave: {}", c.speed);
        assert!(c.pos.x > 2.5, "avanzó: {}", c.pos.x);
    }

    #[test]
    fn unpowered_rail_brakes_hard() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        for x in 1..15 {
            place(&mut w, x, 1, 2, blocks::POWERED_RAIL);
        }
        // rails_lit vacío = todos apagados.
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 1, 2), CartKind::Empty);
        mgr.carts[0].speed = 4.0;
        mgr.carts[0].heading = vec3(1.0, 0.0, 0.0);
        let dt = 1.0 / 20.0;
        // 4 m/s / 48 m/s² ≈ 0.083 s ≈ 2 ticks para detenerse.
        for _ in 0..10 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        assert_eq!(c.speed, 0.0, "el raíl apagado frena a 0");
    }

    #[test]
    fn lit_powered_rail_boosts_to_max_speed() {
        let mut w = flat_room(0, 1, 0, 24, 4);
        for x in 1..23 {
            place(&mut w, x, 1, 2, blocks::POWERED_RAIL);
            w.rs.rails_lit.insert((x, 1, 2));
        }
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 1, 2), CartKind::Empty);
        let dt = 1.0 / 20.0;
        // Desde el reposo: 8 m/s / 18 m/s² ≈ 0.44 s ≈ 9 ticks.
        for _ in 0..20 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        assert!(
            (c.speed - MAX_SPEED).abs() < 0.01,
            "acelera hasta el límite de 8 m/s: {}",
            c.speed
        );
        // 20 ticks a ~8 m/s ≈ 6-7 bloques recorridos.
        assert!(c.pos.x > 7.0, "recorrió: {}", c.pos.x);
    }

    #[test]
    fn slope_gravity_accelerates_downhill() {
        let mut w = flat_room(0, 1, 0, 16, 8);
        // Rampa descendente: (2,3,2) arriba ... (5,1,2)... pendiente
        // hacia el este bajando: raíl en (2,4,2), (3,3,2), (4,2,2), y
        // llano (5,1,2)... (6,1,2).
        place(&mut w, 2, 4, 2, blocks::RAIL);
        place(&mut w, 3, 3, 2, blocks::RAIL);
        place(&mut w, 4, 2, 2, blocks::RAIL);
        place(&mut w, 5, 1, 2, blocks::RAIL);
        place(&mut w, 6, 1, 2, blocks::RAIL);
        let mut mgr = CartManager::new();
        // La vagoneta empieza ARRIBA (2,4,2)Heading hacia el este-bajo.
        let id = mgr.spawn((2, 4, 2), CartKind::Empty);
        mgr.carts[0].heading = move_heading(0, -1); // baja hacia +X
        mgr.carts[0].speed = 0.5;
        let dt = 1.0 / 20.0;
        let x0 = mgr.get(id).unwrap().pos.x;
        for _ in 0..10 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        // La gravedad en rampa (22.6 m/s²) la acelera hacia abajo.
        assert!(c.pos.x > x0 + 0.5, "baja la rampa: {}", c.pos.x);
        assert!(c.pos.y < 4.0, "pierde altura: {}", c.pos.y);
    }

    #[test]
    fn unpowered_rail_holds_on_slope() {
        let mut w = flat_room(0, 1, 0, 16, 8);
        // Rampa: (2,2,2) sube hacia +X hasta (3,3,2).
        place(&mut w, 2, 2, 2, blocks::POWERED_RAIL);
        place(&mut w, 3, 3, 2, blocks::RAIL);
        w.rs.rails_lit.clear(); // apagado.
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 2, 2), CartKind::Empty);
        mgr.carts[0].heading = move_heading(0, 1); // subiría hacia +X
        mgr.carts[0].speed = 0.0;
        let dt = 1.0 / 20.0;
        for _ in 0..20 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        // wiki Powered Rail: el raíl apagado SUJETA en pendiente.
        assert_eq!(c.speed, 0.0, "sujeta en la rampa");
        assert!(c.pos.x < 2.6, "no se mueve: {}", c.pos.x);
    }

    #[test]
    fn cart_turns_on_curve() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        // Recta este-oeste + curva al sur: (2..5,1,2) y (5,1,3), (5,1,4).
        for x in 2..6 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        place(&mut w, 5, 1, 3, blocks::RAIL);
        place(&mut w, 5, 1, 4, blocks::RAIL);
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 1, 2), CartKind::Empty);
        mgr.carts[0].speed = 3.0;
        mgr.carts[0].heading = vec3(1.0, 0.0, 0.0);
        let dt = 1.0 / 20.0;
        // Enough ticks to travel ~3 blocks and reach the curve.
        for _ in 0..40 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        // Después de la curva debe haber girado hacia el sur (+Z).
        assert!(c.pos.z > 2.6, "giró hacia el sur: z={}", c.pos.z);
    }

    #[test]
    fn offtrack_decelerates_and_snaps_back() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        // Vía del 2 al 5; la vagoneta se sale por el este (x>6).
        for x in 2..=5 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        let mut mgr = CartManager::new();
        let id = mgr.spawn((5, 1, 2), CartKind::Empty);
        mgr.carts[0].speed = 2.0;
        mgr.carts[0].heading = vec3(1.0, 0.0, 0.0);
        let dt = 1.0 / 20.0;
        // Ticks suficientes para salir de la vía, rodar y volver.
        for _ in 0..60 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(id).unwrap();
        // Wiki: decelera 1-2 bloques y vuelve a la vía. La vía más
        // cercana está en x ≤ 5.5; el snap la devuelve.
        assert!(c.on_track(&w), "volvió a la vía");
        assert!(c.cell.0 <= 5, "celda de la vía: {:?}", c.cell);
    }

    #[test]
    fn carts_collide_and_stop() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        for x in 1..15 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        let mut mgr = CartManager::new();
        let a = mgr.spawn((2, 1, 2), CartKind::Empty);
        let b = mgr.spawn((5, 1, 2), CartKind::Empty);
        let ia = mgr.find(a).unwrap();
        mgr.carts[ia].speed = 4.0;
        mgr.carts[ia].heading = vec3(1.0, 0.0, 0.0);
        let dt = 1.0 / 20.0;
        for _ in 0..60 {
            mgr.tick(&w, dt, &[]);
        }
        let ca = mgr.get(a).unwrap();
        let cb = mgr.get(b).unwrap();
        // La A choca con la B (que estaba parada): A se detiene detrás.
        assert!(ca.pos.x < cb.pos.x - 0.5, "A se detiene detrás de B");
        assert_eq!(cb.speed, 0.0, "B quieta (colisión normal no empuja)");
    }

    #[test]
    fn furnace_cart_pushes_others() {
        // Vía LARGA (46 bloques): en 60 ticks el tren recorre ~20 y no
        // puede salir por el final (seno eso el snap lo devolvería y
        // ambas quedarían apiladas).
        let mut w = flat_room(0, 1, 0, 48, 4);
        for x in 1..47 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        let mut mgr = CartManager::new();
        let f = mgr.spawn((2, 1, 2), CartKind::Furnace);
        let b = mgr.spawn((6, 1, 2), CartKind::Empty);
        let fi = mgr.find(f).unwrap();
        mgr.carts[fi].speed = 3.0;
        mgr.carts[fi].heading = vec3(1.0, 0.0, 0.0);
        mgr.carts[fi].fuel = 100;
        let dt = 1.0 / 20.0;
        for _ in 0..60 {
            mgr.tick(&w, dt, &[]);
        }
        let cf = mgr.get(f).unwrap();
        let cb = mgr.get(b).unwrap();
        // El horno EMPUJA (tren): la B se mueve y ambas siguen.
        assert!(cb.pos.x > 6.1, "la B fue empujada: {}", cb.pos.x);
        assert!(cf.pos.x < cb.pos.x, "el horno queda detrás");
        // El combustible se consumió.
        assert!(cf.fuel < 100, "combustible consumido: {}", cf.fuel);
    }

    #[test]
    fn furnace_burns_fuel_and_boosts() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        for x in 1..15 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        let mut mgr = CartManager::new();
        let f = mgr.spawn((2, 1, 2), CartKind::Furnace);
        let fi = mgr.find(f).unwrap();
        mgr.carts[fi].heading = vec3(1.0, 0.0, 0.0);
        mgr.carts[fi].fuel = FUEL_TICKS_PER_COAL;
        let dt = 1.0 / 20.0;
        for _ in 0..20 {
            mgr.tick(&w, dt, &[]);
        }
        let c = mgr.get(f).unwrap();
        // El motor arranca desde el reposo (wiki regla 1) y gasta 1
        // tick por tick.
        assert!(c.speed > 1.0, "aceleró con el horno: {}", c.speed);
        assert_eq!(c.fuel, FUEL_TICKS_PER_COAL - 20);
    }

    #[test]
    fn obstacle_stops_cart() {
        let mut w = flat_room(0, 1, 0, 16, 4);
        for x in 1..15 {
            place(&mut w, x, 1, 2, blocks::RAIL);
        }
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 1, 2), CartKind::Empty);
        mgr.carts[0].speed = 4.0;
        mgr.carts[0].heading = vec3(1.0, 0.0, 0.0);
        // Un ítem en la celda (4,1,2): la vagoneta se detiene al
        // alcanzarla (wiki: "stops at dropped items").
        let obstacle = vec3(4.5, 1.0, 2.5);
        let dt = 1.0 / 20.0;
        for _ in 0..40 {
            mgr.tick(&w, dt, &[obstacle]);
        }
        let c = mgr.get(id).unwrap();
        assert_eq!(c.speed, 0.0, "se detuvo con el ítem delante");
        assert!(c.pos.x < 4.5, "no pasó de largo: {}", c.pos.x);
    }

    #[test]
    fn raycast_carts_finds_nearest() {
        let _w = flat_room(0, 1, 0, 16, 4);
        let mut mgr = CartManager::new();
        let a = mgr.spawn((3, 1, 2), CartKind::Empty);
        mgr.spawn((8, 1, 2), CartKind::Empty);
        // Desde (1.5, 1.5, 2.5) hacia el este: la más cercana es A.
        let hit = mgr.raycast_carts(vec3(1.5, 1.35, 2.5), vec3(1.0, 0.0, 0.0), 5.0);
        assert_eq!(hit.map(|h| h.0), Some(a));
        // Fuera de alcance: None.
        assert!(mgr.raycast_carts(vec3(1.5, 1.35, 2.5), vec3(1.0, 0.0, 0.0), 1.0).is_none());
    }

    #[test]
    fn push_accelerates_cart() {
        let _w = flat_room(0, 1, 0, 16, 4);
        let mut mgr = CartManager::new();
        let id = mgr.spawn((2, 1, 2), CartKind::Empty);
        mgr.carts[0].heading = vec3(1.0, 0.0, 0.0);
        // Empujón del jugador andando (4.3 m/s) hacia el este.
        for _ in 0..10 {
            mgr.push(id, 4.3, 1.0 / 60.0);
        }
        let c = mgr.get(id).unwrap();
        assert!(c.speed > 1.0, "el empujón la acelera: {}", c.speed);
    }

    #[test]
    fn kind_u8_roundtrip() {
        assert_eq!(CartKind::Empty.as_u8(), 0);
        assert_eq!(CartKind::Furnace.as_u8(), 1);
        assert_eq!(CartKind::Chest.as_u8(), 2);
        assert_eq!(CartKind::from_u8(0), CartKind::Empty);
        assert_eq!(CartKind::from_u8(1), CartKind::Furnace);
        assert_eq!(CartKind::from_u8(2), CartKind::Chest);
        assert_eq!(CartKind::from_u8(7), CartKind::Empty);
    }

    #[test]
    fn chest_cart_spawns_with_empty_slots() {
        let mut mgr = CartManager::new();
        let id = mgr.spawn((3, 4, 5), CartKind::Chest);
        let c = mgr.get(id).unwrap();
        assert_eq!(c.kind, CartKind::Chest);
        assert_eq!(c.chest_slots.len(), crate::chest::CHEST_SLOTS);
        assert!(crate::chest::is_empty(&c.chest_slots));
        // Los demás tipos también llevan el campo (vacío).
        let id2 = mgr.spawn((6, 4, 5), CartKind::Empty);
        assert!(crate::chest::is_empty(&mgr.get(id2).unwrap().chest_slots));
    }

    #[test]
    fn chest_slot_sets_roundtrip_through_save_order() {
        let mut mgr = CartManager::new();
        let id_a = mgr.spawn((1, 0, 1), CartKind::Chest);
        let id_b = mgr.spawn((2, 0, 1), CartKind::Empty);
        let ci = mgr.find(id_a).unwrap();
        mgr.carts[ci].chest_slots[0] =
            crate::inventory::Slot::of(crate::blocks::STONE as u16, 10);
        let sets = mgr.chest_slot_sets();
        assert_eq!(sets.len(), 2);
        // Reconstrucción (save.rs v10): el registro v9 + los sets en
        // orden reproducen el contenido.
        let saved = mgr.to_saved();
        let mut mgr2 = CartManager::from_saved(saved);
        mgr2.apply_chest_slot_sets(sets.clone());
        // from_saved asigna ids secuenciales desde 0 (igual que el
        // gestor original), así que el orden se conserva.
        let c0_id = mgr2.carts[0].id;
        let c1_id = mgr2.carts[1].id;
        assert_eq!(c0_id, id_a);
        assert_eq!(c1_id, id_b);
        let c = mgr2.get(c0_id).unwrap();
        assert_eq!(c.chest_slots[0].item, crate::blocks::STONE as u16);
        assert_eq!(c.chest_slots[0].count, 10);
        // La segunda vagoneta (índice 1) sigue vacía.
        assert!(crate::chest::is_empty(&mgr2.get(c1_id).unwrap().chest_slots));
        // Sets sobrantes: no panic; vagonetas extra quedan vacías.
        let mut mgr3 = CartManager::from_saved(vec![]);
        mgr3.apply_chest_slot_sets(sets);
        assert!(mgr3.is_empty());
        // El spawn original también existía (id_b).
        assert!(mgr.get(id_b).is_some());
    }

    #[test]
    fn heading_helpers() {
        let h = move_heading(0, 0);
        assert!((h - vec3(1.0, 0.0, 0.0)).length() < 1e-5);
        let h = move_heading(2, 1);
        assert!((h.length() - 1.0).abs() < 1e-5, "normalizado");
        assert_eq!(heading_dir(h), 2);
        assert_eq!(heading_dy(h), 1);
        let h = move_heading(3, -1);
        assert_eq!(heading_dir(h), 3);
        assert_eq!(heading_dy(h), -1);
        assert_eq!(rev_dir(0), 1);
        assert_eq!(rev_dir(2), 3);
    }
}