//! Fase 18C — Pesca (ROADMAP 18C §3; wiki Fishing_Rod_2011): la
//! máquina de estados del BOBER (flotador). Módulo PURO de lógica:
//! no toca el GL ni el Boot — el llamador (main.rs) le da el mundo,
//! el acumulador de 20 Hz y los efectos (drops, durabilidad).
//!
//! Wiki literal (`.wiki_research/Fishing_Rod_2011.wiki`):
//! - «Players can cast the line using the right mouse button.
//!   Right-clicking again will reel the line in.»
//! - Durabilidad al recoger (§Reeling Problems): «If the bobber
//!   lands on a wall/ground and is then reeled in, it will count as
//!   a **double** durability use ... while successfully reeling a
//!   fish counts as **one** use. Reeling the bobber in while in
//!   water, but before a fish has been caught will **not count** as
//!   a use.» Y «reeling it up before it reaches its destination does
//!   not reduce its durability» (vuelo = 0 usos).
//! - Auto-recogida: «The line will be reeled in automatically if the
//!   player wanders more than **34 blocks** away from the place the
//!   bobber is stuck in.»
//! - Picada: «the bobber ... will sink briefly before bobbing back
//!   up ... The line must be reeled in at that precise moment
//!   otherwise the catch will escape. The line can be left there to
//!   wait for another catch opportunity as long as needed.»
//! - Catch: «a Raw Fish will fly out of the water and land somewhere
//!   around the fisher.»
//! - Bobber clavado en un sólido NO pesca («player-made fishing
//!   pools need to be built accordingly»).
//! - Timeout: «The line will disappear after 60 seconds if nothing
//!   gets hooked, although this timer is reset every time the hook
//!   is cast in the water.» — VESTIGIAL en este clon: el retardo de
//!   picada (2..8 s, valor de relleno documentado) siempre es < 60 s,
//!   así que la línea nunca caduca sola; un bobber clavado en sólido
//!   espera a ser recogido o a la auto-recogida (>34 bloques).
//!
//! Desviaciones documentadas (ROADMAP 18C §6): el enganche de mobs /
//! barcas / vagonetas con la caña NO se implementa; la trivia
//! «fish are easier to catch during rain» (Raw_Fish_2011) tampoco;
//! el bobber NO se persiste (se pierde al guardar/cargar y al cruzar
//! de dimensión — la wiki no habla de persistencia del bobber).
//! Simplificación: si el agua bajo el bobber se excava mientras flota,
//! el bobber sigue en la superficie (no cae).

use macroquad::math::{vec3, Vec3};

use crate::blocks;
use crate::drops::DropManager;
use crate::inventory::{Inventory, Slot};
use crate::items;
use crate::world::World;

/// Paso de física: 1 tick de juego (20 Hz — mismo ritmo que el resto
/// de subsistemas; el acumulador entero de ms vive en main.rs).
pub const TICK_DT: f32 = 1.0 / 20.0;

/// Velocidad de lanzamiento del bobber (m/s). VALOR DE RELLENO
/// DOCUMENTADO: la wiki 2011 no da cifras. Con gravedad 20 y ojos a
/// ~1.6 m sobre el suelo, un lanzamiento horizontal recorre ~6-7 m
/// antes de tocar el suelo — distancia de pesca cómoda. Apuntar hacia
/// ARREA permite piscinas 1×1 («the bobber's initial velocity is
/// wasted moving up», wiki Fishing_Rod_2011) — sale natural de la
/// física.
pub const CAST_SPEED: f32 = 12.0;

/// Gravedad del bobber (m/s²) — la de los drops de ítems
/// ([`crate::drops::GRAVITY`]), no la del jugador (32): el bobber es
/// un proyectil ligero.
pub const GRAVITY: f32 = 20.0;

/// Auto-recogida (wiki literal): «more than **34 blocks** away».
pub const AUTO_REEL_DIST: f32 = 34.0;

/// Ventana de picada en ticks (1.0 s). VALOR DE RELLENO DOCUMENTADO:
/// la wiki dice «sink briefly» sin cifras.
pub const BITE_WINDOW_TICKS: u32 = 20;

/// Retardo mínimo de picada tras entrar en el agua (2 s = 40 ticks).
/// VALOR DE RELLENO DOCUMENTADO (la wiki calla cifras; el rango
/// 2..8 s es una aproximación del comportamiento observado en 1.0).
pub const BITE_DELAY_MIN: u32 = 40;

/// Retardo máximo de picada tras entrar en el agua (8 s = 160 ticks).
pub const BITE_DELAY_MAX: u32 = 160;

/// Hundimiento VISUAL del bobber al picar (bloques). La wiki: «the
/// bobber ... will sink briefly before bobbing back up».
pub const BITE_SINK: f32 = 0.25;

/// Estado del bobber (máquina de estados — ROADMAP 18C §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BobberState {
    /// En el aire (gravedad). Voxel sólido → [`BobberState::Stuck`];
    /// voxel de AGUA → [`BobberState::Water`]; la LAVA no es agua
    /// ([`blocks::is_water`] false) → el bobber la atraviesa hasta un
    /// sólido o agua (la trivia wiki de «clip through lava and fall
    /// forever» es un BUG de 2011 — desviación documentada).
    Flying,
    /// Flotando en la superficie del agua: cuenta el retardo de
    /// picada. NO pesca si está clavado en sólido (wiki).
    Water,
    /// Clavado en un sólido (pared/suelo): NO pesca; recogerlo cuesta
    /// DURABILIDAD DOBLE (wiki literal).
    Stuck,
    /// PICADA: ventana abierta ([`BITE_WINDOW_TICKS`]). Recoger dentro
    /// de la ventana = CAPTURA (Raw Fish); fuera = «the catch will
    /// escape» → vuelve a [`BobberState::Water`] con nuevo retardo.
    Bite,
}

/// El bobber (UNO solo — el jugador solo puede sostener una caña).
#[derive(Clone, Copy, Debug)]
pub struct Bobber {
    /// Centro del bobber (bloques del mundo).
    pub pos: Vec3,
    /// Velocidad actual (m/s).
    pub vel: Vec3,
    pub state: BobberState,
    /// Ticks desde el lanzamiento.
    pub age: u32,
    /// Ticks en el agua desde la última entrada (timer de picada).
    pub water_age: u32,
    /// Ticks que faltan para la próxima picada (se sortea al entrar
    /// en el agua y al escapaar un captura).
    pub bite_delay_ticks: u32,
    /// Ticks restantes de la ventana de picada (estado [`Bite`]).
    pub bite_window_ticks: u32,
    /// Y de la superficie del agua donde flota (el bobber se apoya en
    /// ella; el hundimiento de la picada es VISUAL — render).
    pub water_y: f32,
}

/// Resultado de recoger la línea (wiki §Reeling Problems).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReelOutcome {
    /// ¿Había captura (estado [`BobberState::Bite`])? → suelta Raw
    /// Fish×1 cerca del pescador.
    pub caught: bool,
    /// Usos de durabilidad gastados: captura 1, clavado en sólido 2,
    /// agua sin captura / vuelo 0 (wiki literal).
    pub uses: u16,
    /// ¿La caña SE ROMPIÓ (durabilidad a 0 — la ranura queda vacía)?
    pub broke: bool,
    /// Estado del bobber en el momento de recoger (para el volcado).
    pub state: BobberState,
}

impl Bobber {
    /// Crea un bobber LANZADO desde `origin` (los ojos del jugador)
    /// hacia `dir` (normalizada) a [`CAST_SPEED`]. `roll` ∈ [0,1)
    /// sorts el retardo de picada inicial.
    pub fn cast(origin: Vec3, dir: Vec3, roll: f32) -> Bobber {
        Bobber {
            pos: origin,
            vel: dir * CAST_SPEED,
            state: BobberState::Flying,
            age: 0,
            water_age: 0,
            bite_delay_ticks: Self::bite_delay(roll),
            bite_window_ticks: 0,
            water_y: 0.0,
        }
    }

    /// Sorteo del retardo de picada: [`BITE_DELAY_MIN`]..=
    /// [`BITE_DELAY_MAX`] ticks (2..8 s — valor de relleno
    /// documentado). Determinista en `roll`.
    pub fn bite_delay(roll: f32) -> u32 {
        let r = roll.clamp(0.0, 0.999_999);
        let span = BITE_DELAY_MAX - BITE_DELAY_MIN + 1;
        BITE_DELAY_MIN + (r * span as f32) as u32
    }

    /// Avanza EXACTAMENTE un tick (1/20 s) de la máquina de estados.
    /// `roll` ∈ [0,1) sorts los retardos de picada (entrada en agua y
    /// captura escapada). El llamador loopéa con su acumulador entero
    /// de ms (patrón [`crate::furnace::TICK_MS`]).
    pub fn tick(&mut self, world: &World, roll: f32) {
        self.age = self.age.saturating_add(1);
        match self.state {
            BobberState::Flying => {
                self.vel.y -= GRAVITY * TICK_DT;
                let np = self.pos + self.vel * TICK_DT;
                let cx = np.x.floor() as i32;
                let cy = np.y.floor() as i32;
                let cz = np.z.floor() as i32;
                let id = world.get(cx, cy, cz);
                if blocks::is_water(id) {
                    // Entra en el AGUA: flota en la SUPERFICIE de la
                    // columna (sube hasta el primer voxel que no sea
                    // agua). La entrada lateral/vertical al agua
                    // funciona igual.
                    let mut sy = cy;
                    while sy + 1 < crate::world::WORLD_HEIGHT as i32
                        && blocks::is_water(world.get(cx, sy + 1, cz))
                    {
                        sy += 1;
                    }
                    self.state = BobberState::Water;
                    self.pos = vec3(np.x, sy as f32 + 1.0, np.z);
                    self.water_y = self.pos.y;
                    self.vel = vec3(0.0, 0.0, 0.0);
                    self.water_age = 0;
                    self.bite_delay_ticks = Self::bite_delay(roll);
                } else if blocks::is_solid(id) {
                    // Se CLAVA en la pared/suelo (wiki: «If the bobber
                    // lands on a wall/ground ...»). NO pesca. La
                    // posición queda en la última celda libre.
                    self.state = BobberState::Stuck;
                    self.vel = vec3(0.0, 0.0, 0.0);
                } else {
                    // Sigue en el aire (el AIR de fuera del mundo es
                    // no-sólido: la caída al vacío la poda el
                    // auto-reclado por distancia en main.rs).
                    self.pos = np;
                }
            }
            BobberState::Water => {
                self.water_age = self.water_age.saturating_add(1);
                if self.water_age >= self.bite_delay_ticks {
                    // ¡PICADA! («the bobber ... will sink briefly» —
                    // el hundimiento es visual, lo aplica el render).
                    self.state = BobberState::Bite;
                    self.bite_window_ticks = BITE_WINDOW_TICKS;
                }
            }
            BobberState::Bite => {
                self.bite_window_ticks = self.bite_window_ticks.saturating_sub(1);
                if self.bite_window_ticks == 0 {
                    // «the catch will escape» — «The line can be left
                    // there to wait for another catch opportunity as
                    // long as needed»: vuelve al agua con NUEVO
                    // retardo (ilimitadas oportunidades).
                    self.state = BobberState::Water;
                    self.water_age = 0;
                    self.bite_delay_ticks = Self::bite_delay(roll);
                }
            }
            BobberState::Stuck => {
                // Clavado: no pasa nada (no pesca — wiki).
            }
        }
    }
}

/// Recoge la línea aplicando las reglas de durabilidad de la wiki
/// (§Reeling Problems — ver el módulo). Lo llaman el paso físico
/// (`player_fish_step` en main.rs) y el comando IA `fish reel`
/// (compartimentan EL MISMO cuerpo). El bobber lo libera el llamador
/// (`boot.fishing = None`) — esta función no muta su estado.
///
/// - `inv`/`slot`: la caña en la mano (se le gasta durabilidad).
/// - `drops`: donde cae el Raw Fish de la captura.
/// - `player_pos`: hacia donde «vuela» el pescado («land somewhere
///   around the fisher» — aproximación documentada: el drop se lanza
///   desde la posición del bobber hacia el jugador con impulso
///   vertical; los drops YA tienen física de caída).
/// - `creative`: en creativo la caña NO se desgasta.
pub fn reel(
    bob: &Bobber,
    inv: &mut Inventory,
    slot: usize,
    drops: &mut DropManager,
    player_pos: Vec3,
    creative: bool,
) -> ReelOutcome {
    // Durabilidad (wiki literal): captura 1 uso; clavado en sólido
    // DOBLE; agua sin captura y vuelo NINGUNO.
    let uses: u16 = match bob.state {
        BobberState::Bite => 1,
        BobberState::Stuck => 2,
        BobberState::Water | BobberState::Flying => 0,
    };
    let mut caught = false;
    if bob.state == BobberState::Bite {
        caught = true;
        // «a Raw Fish will fly out of the water and land somewhere
        // around the fisher» (wiki Fishing_Rod_2011 §Usage).
        drops.spawn(bob.pos + vec3(0.0, 0.4, 0.0), items::RAW_FISH, 1);
        if let Some(d) = drops.drops.last_mut() {
            let to = player_pos - bob.pos;
            // Impulso hacia el jugador + hacia arriba (arcos de los
            // drops). Aproximación documentada de «land somewhere
            // around the fisher».
            d.vel = vec3(to.x * 0.5, 4.5, to.z * 0.5);
        }
    }
    let mut broke = false;
    if uses > 0 && !creative {
        if let Some(s) = inv.slots.get_mut(slot) {
            if s.item == items::FISHING_ROD && s.dur > 0 {
                s.dur = s.dur.saturating_sub(uses);
                if s.dur == 0 {
                    // wiki Durability: al agotarse la herramienta se
                    // rompe (la ranura queda vacía — mismo patrón que
                    // `damage_tool`).
                    *s = Slot::EMPTY;
                    broke = true;
                }
            }
        }
    }
    ReelOutcome {
        caught,
        uses,
        broke,
        state: bob.state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Roll fijo para tests deterministas.
    fn roll() -> f32 {
        0.5
    }

    #[test]
    fn fase18c_bite_delay_dentro_de_rango() {
        // 2..8 s = 40..160 ticks (relleno documentado).
        assert_eq!(Bobber::bite_delay(0.0), BITE_DELAY_MIN);
        assert_eq!(Bobber::bite_delay(0.999_999), BITE_DELAY_MAX);
        assert_eq!(Bobber::bite_delay(-1.0), BITE_DELAY_MIN);
        assert_eq!(Bobber::bite_delay(2.0), BITE_DELAY_MAX);
        let mid = Bobber::bite_delay(0.5);
        assert!(mid >= BITE_DELAY_MIN && mid <= BITE_DELAY_MAX);
    }

    #[test]
    fn fase18c_cast_inicia_en_vuelo() {
        let b = Bobber::cast(vec3(0.0, 20.0, 0.0), vec3(0.0, 0.0, -1.0), roll());
        assert_eq!(b.state, BobberState::Flying);
        assert_eq!(b.vel.z, -CAST_SPEED);
        assert_eq!(b.age, 0);
        assert!(b.bite_delay_ticks >= BITE_DELAY_MIN);
    }

    #[test]
    fn fase18c_reel_sin_linea_no_aplica_nada() {
        // reel() con estado Agua sin captura: 0 usos, sin catch.
        let mut inv = Inventory::new();
        inv.add(items::FISHING_ROD, 1);
        let mut drops = DropManager::new();
        let bob = Bobber {
            pos: vec3(0.0, 20.0, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            state: BobberState::Water,
            age: 0,
            water_age: 0,
            bite_delay_ticks: 100,
            bite_window_ticks: 0,
            water_y: 20.0,
        };
        let out = reel(&bob, &mut inv, 0, &mut drops, vec3(0.0, 20.0, 0.0), false);
        assert!(!out.caught);
        assert_eq!(out.uses, 0);
        assert!(!out.broke);
        assert_eq!(drops.len(), 0);
        // La caña sigue intacta.
        assert_eq!(inv.selected(0).dur, items::max_durability(items::FISHING_ROD));
    }

    #[test]
    fn fase18c_reel_captura_cuesta_1_uso_y_suelta_pescado() {
        let mut inv = Inventory::new();
        inv.add(items::FISHING_ROD, 1);
        let mut drops = DropManager::new();
        let bob = Bobber {
            pos: vec3(0.0, 20.0, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            state: BobberState::Bite,
            age: 0,
            water_age: 0,
            bite_delay_ticks: 0,
            bite_window_ticks: 15,
            water_y: 20.0,
        };
        let out = reel(&bob, &mut inv, 0, &mut drops, vec3(3.0, 20.0, 0.0), false);
        assert!(out.caught);
        assert_eq!(out.uses, 1);
        assert!(!out.broke);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops.drops[0].item, items::RAW_FISH);
        // Durabilidad gastada: 65 → 64.
        assert_eq!(inv.selected(0).dur, 64);
    }

    #[test]
    fn fase18c_reel_clavado_cuesta_doble() {
        let mut inv = Inventory::new();
        inv.add(items::FISHING_ROD, 1);
        let mut drops = DropManager::new();
        let bob = Bobber {
            pos: vec3(0.0, 20.0, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            state: BobberState::Stuck,
            age: 0,
            water_age: 0,
            bite_delay_ticks: 0,
            bite_window_ticks: 0,
            water_y: 0.0,
        };
        let out = reel(&bob, &mut inv, 0, &mut drops, vec3(0.0, 20.0, 0.0), false);
        assert!(!out.caught);
        assert_eq!(out.uses, 2);
        assert_eq!(inv.selected(0).dur, 63);
    }

    #[test]
    fn fase18c_creativo_no_gasta_durabilidad() {
        let mut inv = Inventory::new();
        inv.add(items::FISHING_ROD, 1);
        let mut drops = DropManager::new();
        let bob = Bobber {
            pos: vec3(0.0, 20.0, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            state: BobberState::Bite,
            age: 0,
            water_age: 0,
            bite_delay_ticks: 0,
            bite_window_ticks: 15,
            water_y: 20.0,
        };
        let out = reel(&bob, &mut inv, 0, &mut drops, vec3(0.0, 20.0, 0.0), true);
        assert!(out.caught);
        assert_eq!(out.uses, 1); // el costo SE reporta...
        assert_eq!(inv.selected(0).dur, 65); // ...pero creativo no lo gasta.
    }

    #[test]
    fn fase18c_caena_se_rompe_a_cero() {
        let mut inv = Inventory::new();
        inv.add(items::FISHING_ROD, 1);
        // Durabilidad artificial a 1 uso: una captura la rompe.
        inv.slots[0].dur = 1;
        let mut drops = DropManager::new();
        let bob = Bobber {
            pos: vec3(0.0, 20.0, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            state: BobberState::Bite,
            age: 0,
            water_age: 0,
            bite_delay_ticks: 0,
            bite_window_ticks: 15,
            water_y: 20.0,
        };
        let out = reel(&bob, &mut inv, 0, &mut drops, vec3(0.0, 20.0, 0.0), false);
        assert!(out.broke);
        assert!(inv.selected(0).is_empty());
    }

    #[test]
    fn fase18c_ciclo_picada_y_escape() {
        // Ciclo Water → Bite → escape → Water SIN que importen los
        // voxels (los estados Water/Bite no leen el mundo): el
        // retardo de picada vence → Bite con ventana completa; la
        // ventana se agota → «the catch will escape» → Water con
        // NUEVO retardo («wait for another catch opportunity as long
        // as needed», wiki — oportunidades ilimitadas).
        let world = crate::world::World::new(crate::world::WORLD_SEED);
        let mut bob = Bobber {
            pos: vec3(0.0, 20.0, 0.0),
            vel: vec3(0.0, 0.0, 0.0),
            state: BobberState::Water,
            age: 0,
            water_age: 0,
            bite_delay_ticks: 3,
            bite_window_ticks: 0,
            water_y: 20.0,
        };
        // 2 ticks: aún no pica.
        bob.tick(&world, 0.5);
        bob.tick(&world, 0.5);
        assert_eq!(bob.state, BobberState::Water);
        assert_eq!(bob.water_age, 2);
        // El 3º tick vence el retardo → PICADA.
        bob.tick(&world, 0.5);
        assert_eq!(bob.state, BobberState::Bite);
        assert_eq!(bob.bite_window_ticks, BITE_WINDOW_TICKS);
        // La ventana se agota (20 ticks) → ESCAPA → Water de nuevo.
        for _ in 0..BITE_WINDOW_TICKS {
            bob.tick(&world, 0.5);
        }
        assert_eq!(bob.state, BobberState::Water);
        assert_eq!(bob.water_age, 0, "el timer de agua se reinicia");
        assert!(
            bob.bite_delay_ticks >= BITE_DELAY_MIN && bob.bite_delay_ticks <= BITE_DELAY_MAX,
            "nuevo retardo sorteo: {}",
            bob.bite_delay_ticks
        );
        // Stuck: NO pesca — los ticks no cambian nada (wiki: el
        // bobber clavado en sólido no atrae capturas).
        let mut stuck = Bobber {
            state: BobberState::Stuck,
            ..bob
        };
        for _ in 0..400 {
            stuck.tick(&world, 0.5);
        }
        assert_eq!(stuck.state, BobberState::Stuck);
    }
}