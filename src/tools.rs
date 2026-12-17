//! Herramientas y velocidad de minado (Fase 6 del roadmap).
//!
//! Wiki: [Durability](https://minecraft.wiki/w/Durability),
//! [Breaking](https://minecraft.wiki/w/Breaking),
//! [Pickaxe](https://minecraft.wiki/w/Pickaxe), [Axe](https://minecraft.wiki/w/Axe),
//! [Shovel](https://minecraft.wiki/w/Shovel), [Sword](https://minecraft.wiki/w/Sword).
//!
//! Datos de Java 1.0:
//!
//! - **Durabilidad** (wiki Durability): cada herramienta soporta
//!   `material.max_durability()` usos (madera 59, piedra 131, hierro 250,
//!   diamante 781 — valores canónicos de la wiki). Romper un bloque
//!   descuenta 1 de durabilidad; al llegar a 0 la herramienta se rompe
//!   (wiki: "When the durability is empty, the item is about to be
//!   destroyed"). En Java 1.0 TODOS los bloques rompidos con herramienta
//!   descontaban durabilidad (el beneficio de los bloques instantáneos
//!   llegó en 1.4.2).
//! - **Velocidad de minado** (wiki Breaking): el tiempo base en segundos es
//!   la dureza del bloque multiplicada por 1.5 si el jugador puede
//!   cosecharlo con la herramienta actual, o por 5 si no; el tiempo final
//!   se divide por la velocidad del material de la herramienta si esta es
//!   la categoría correcta. Java 1.0 usaba una tabla por material hoy poco
//!   documentada; se implementa la fórmula documentada de la wiki, que
//!   reproduce sus tablas (p.ej. roble a mano = 3 s, roble con hacha de
//!   madera = 1.5 s) y preserva el comportamiento por niveles: la mano
//!   pico sobre piedra tarda 7.5 s y no cosecha.
//! - Los bloques con dureza <= 0 (Antorcha) se rompen al instante.
//! - Las espadas no son herramienta de minado (ninguna bloque coincide con
//!   su categoría): solo acelaran el combate (Fase 9/10).
//!
//! Todo es lógica pura testeable sin OpenGL.

use crate::blocks;
use crate::items::{self, ToolInfo};

/// Tiempo de minado por defecto para bloques no rompibles (infinito).
pub const UNBREAKABLE: f32 = f32::INFINITY;

/// Segundos que tarda en romperse `block_id` con `tool` (None = a mano).
/// `f32::INFINITY` si el bloque no es rompible; 0.0 si es instantáneo.
pub fn break_seconds(block_id: u8, tool: Option<&ToolInfo>) -> f32 {
    if !blocks::breakable(block_id) {
        return UNBREAKABLE;
    }
    // Fase 11 (wiki Obsidian 2011): la Obsidiana tiene tiempos propios,
    // no la fórmula general: "Each obsidian block takes 10 seconds to
    // mine when using a diamond pick. It can be broken with a
    // non-diamond pickaxe, but this takes 50 seconds ... In 1.0.0, it
    // takes 4 minutes and 10 seconds to break obsidian using your fist
    // or a non-pickaxe item."
    if block_id == blocks::OBSIDIAN {
        return match tool {
            Some(t) if t.kind == items::ToolKind::Pickaxe && t.material == items::Material::Diamond => 10.0,
            Some(t) if t.kind == items::ToolKind::Pickaxe => 50.0,
            _ => 250.0,
        };
    }
    // Fase 20 (wiki Fence_2011): «Fences are one of the many blocks
    // that are **broken more quickly with a sword**, but deals double
    // damage to it». La espada aplica SU velocidad de material a la
    // valla (tabla de materiales existente — sin multiplicadores
    // inventados; la valla suelta sí misma con cualquier herramienta,
    // así que la base es ×1.5). El desgaste ×2 de la espada vive en
    // el llamador (`break_with_tool`, ROADMAP 20 §3.6).
    if block_id == blocks::FENCE {
        if let Some(t) = tool {
            if t.kind == items::ToolKind::Sword {
                return blocks::def(block_id).hardness * 1.5 / t.material.speed();
            }
        }
    }
    let def = blocks::def(block_id);
    if def.hardness <= 0.0 {
        return 0.0; // instantáneo (wiki Breaking: bloques instantáneos).
    }
    // ¿Se cosecha el bloque con la herramienta actual? (reglas de drop).
    let harvests = !items::drops_for(block_id, 0.9, tool.copied()).is_empty();
    let base = def.hardness * if harvests { 1.5 } else { 5.0 };
    // Velocidad del material si la categoría coincide con la del bloque.
    // Fase 20 FIX: la comparación `def.tool == t.kind.category()` daba
    // TRUE cuando AMBOS eran None (espada categoría None + bloque
    // tool=None → la espada aceleraba bloques como el vidrio/las
    // flores) — la intención documentada es «las espadas NO son
    // herramienta de minado (ningún bloque coincide con su
    // categoría)»; se exige categoría Some explícita.
    let speed = match tool {
        Some(t) if def.tool.is_some() && def.tool == t.kind.category() => t.material.speed(),
        _ => 1.0,
    };
    base / speed
}

/// Estado de "mantener pulsado para minar" (wiki Breaking: el bloque se
/// rompe tras mantener el clic; el progreso se reinicia si cambia el
/// blanco, se suelta el botón o el bloque deja de ser rompible).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Miner {
    /// Bloque siendo minado (celda entera).
    pub target: Option<(i32, i32, i32)>,
    /// Progreso [0,1): segundos minados / segundos necesarios.
    pub progress: f32,
}

impl Miner {
    pub fn new() -> Miner {
        Miner {
            target: None,
            progress: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.target = None;
        self.progress = 0.0;
    }

    /// Avanza el minado un frame. `holding` = botón izquierdo mantenido;
    /// `target` = bloque apuntado (None = nada en el alcance); `seconds` =
    /// tiempo de minado (<= 0 = instantáneo, lo gestiona el llamador).
    /// Devuelve true si el bloque quedó completamente minado este frame.
    pub fn update(
        &mut self,
        dt: f32,
        holding: bool,
        target: Option<(i32, i32, i32)>,
        seconds: f32,
    ) -> bool {
        if !holding || seconds <= 0.0 || !seconds.is_finite() {
            self.reset();
            return false;
        }
        match target {
            None => {
                self.reset();
                false
            }
            Some(t) => {
                if self.target != Some(t) {
                    // Otro blanco: el progreso empieza de cero.
                    self.target = Some(t);
                    self.progress = 0.0;
                }
                self.progress += dt / seconds;
                if self.progress >= 1.0 {
                    self.reset();
                    return true;
                }
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items;

    fn tool(id: u16) -> ToolInfo {
        items::tool_info(id).expect("ítem herramienta")
    }

    #[test]
    fn bare_hand_times_match_wiki_tables() {
        // Roble a mano: 3 s (tabla wiki Axe: "Logs, Default 3").
        let t = break_seconds(blocks::OAK_LOG, None);
        assert!((t - 3.0).abs() < 1e-4, "log a mano = {}", t);
        // Tierra a mano: 0.5 × 1.5 = 0.75 s.
        let t = break_seconds(blocks::DIRT, None);
        assert!((t - 0.75).abs() < 1e-4);
        // Piedra a mano: NO cosecha -> 1.5 × 5 = 7.5 s.
        let t = break_seconds(blocks::STONE, None);
        assert!((t - 7.5).abs() < 1e-4);
        // Antorcha: instantánea.
        assert_eq!(break_seconds(blocks::TORCH, None), 0.0);
        // Bedrock y AIR: no rompibles.
        assert_eq!(break_seconds(blocks::BEDROCK, None), UNBREAKABLE);
        assert_eq!(break_seconds(blocks::AIR, None), UNBREAKABLE);
    }

    #[test]
    fn correct_tool_speeds_up_mining() {
        // Roble con hacha de madera: 2 × 1.5 / 2 = 1.5 s (tabla wiki Axe).
        let t = break_seconds(blocks::OAK_LOG, Some(&tool(items::WOODEN_AXE)));
        assert!((t - 1.5).abs() < 1e-4, "log hacha madera = {}", t);
        // Hacha de piedra: 2 × 1.5 / 4 = 0.75 s.
        let t = break_seconds(blocks::OAK_PLANKS, Some(&tool(items::STONE_AXE)));
        assert!((t - 0.75).abs() < 1e-4);
        // Tierra con pala de madera: 0.5 × 1.5 / 2 = 0.375 s.
        let t = break_seconds(blocks::DIRT, Some(&tool(items::WOODEN_SHOVEL)));
        assert!((t - 0.375).abs() < 1e-4);
        // Monotonía por niveles en piedra (con pico se cosecha):
        // madera 1.125 > piedra 0.5625 > hierro 0.375 > diamante 0.28125.
        let stone = |id: u16| break_seconds(blocks::STONE, Some(&tool(id)));
        let wood = stone(items::WOODEN_PICKAXE);
        let st = stone(items::STONE_PICKAXE);
        let iron = stone(items::IRON_PICKAXE);
        let dia = stone(items::DIAMOND_PICKAXE);
        assert!((wood - 1.125).abs() < 1e-4);
        assert!((st - 0.5625).abs() < 1e-4);
        assert!((iron - 0.375).abs() < 1e-4);
        assert!((dia - 0.28125).abs() < 1e-4);
        assert!(wood > st && st > iron && iron > dia);
    }

    #[test]
    fn wrong_tool_category_gets_no_speed_bonus() {
        // Pico sobre tierra: categoría incorrecta -> velocidad de mano.
        let hand = break_seconds(blocks::DIRT, None);
        let with_pick = break_seconds(blocks::DIRT, Some(&tool(items::WOODEN_PICKAXE)));
        assert!((hand - with_pick).abs() < 1e-4);
        // Espada sobre cualquier bloque: nunca es herramienta de minado.
        let sword = break_seconds(blocks::STONE, Some(&tool(items::IRON_SWORD)));
        assert!((sword - 7.5).abs() < 1e-4, "espada no cosecha piedra");
        // Pico sobre tablones: no acelera (categoría hacha).
        let hand2 = break_seconds(blocks::OAK_PLANKS, None);
        let pick = break_seconds(blocks::OAK_PLANKS, Some(&tool(items::DIAMOND_PICKAXE)));
        assert!((hand2 - pick).abs() < 1e-4);
    }

    #[test]
    fn miner_state_machine() {
        let mut m = Miner::new();
        // Sin botón: no progresa.
        assert!(!m.update(0.1, false, Some((1, 2, 3)), 1.0));
        assert_eq!(m.progress, 0.0);
        // Mantener sobre un blanco de 1 s: progreso por frames.
        assert!(!m.update(0.5, true, Some((1, 2, 3)), 1.0));
        assert!((m.progress - 0.5).abs() < 1e-6);
        assert_eq!(m.target, Some((1, 2, 3)));
        // Completar: true y reinicio.
        assert!(m.update(0.5, true, Some((1, 2, 3)), 1.0));
        assert_eq!(m.progress, 0.0);
        assert_eq!(m.target, None);
        // Cambiar de blanco reinicia el progreso.
        m.update(0.9, true, Some((1, 2, 3)), 1.0);
        assert!(m.progress > 0.8);
        m.update(0.0, true, Some((4, 5, 6)), 1.0);
        assert!((m.progress).abs() < 1e-6, "otro blanco reinicia");
        assert_eq!(m.target, Some((4, 5, 6)));
        // Soltar el botón reinicia.
        m.update(0.5, true, Some((4, 5, 6)), 1.0);
        m.update(0.1, false, Some((4, 5, 6)), 1.0);
        assert_eq!(m.progress, 0.0);
        assert_eq!(m.target, None);
        // Sin blanco en el alcance: reinicia.
        m.update(0.5, true, Some((1, 1, 1)), 1.0);
        m.update(0.1, true, None, 1.0);
        assert_eq!(m.progress, 0.0);
        // Instantáneo (0 s) o no rompible (inf): el llamador lo gestiona.
        assert!(!m.update(0.1, true, Some((1, 1, 1)), 0.0));
        assert!(!m.update(0.1, true, Some((1, 1, 1)), UNBREAKABLE));
        assert_eq!(m.progress, 0.0);
    }

    #[test]
    fn miner_progress_clamps_behavior() {
        let mut m = Miner::new();
        // dt grande: completa en un frame.
        assert!(m.update(5.0, true, Some((0, 0, 0)), 1.0));
    }

    #[test]
    fn obsidian_times_match_wiki_2011() {
        // wiki Obsidian (época 1.0): diamante 10 s; otro pico 50 s;
        // a mano o no-pico 4 min 10 s = 250 s.
        let dia_pick = tool(items::DIAMOND_PICKAXE);
        let iron_pick = tool(items::IRON_PICKAXE);
        let stone_pick = tool(items::STONE_PICKAXE);
        let dia_sword = tool(items::DIAMOND_SWORD);
        assert!((break_seconds(blocks::OBSIDIAN, Some(&dia_pick)) - 10.0).abs() < 1e-4);
        assert!((break_seconds(blocks::OBSIDIAN, Some(&iron_pick)) - 50.0).abs() < 1e-4);
        assert!((break_seconds(blocks::OBSIDIAN, Some(&stone_pick)) - 50.0).abs() < 1e-4);
        assert!((break_seconds(blocks::OBSIDIAN, Some(&dia_sword)) - 250.0).abs() < 1e-4);
        assert!((break_seconds(blocks::OBSIDIAN, None) - 250.0).abs() < 1e-4);
        // Rompible (con los tiempos de arriba), no instantáneo.
        assert!(blocks::breakable(blocks::OBSIDIAN));
    }

    /// Fase 20 (wiki Fence_2011: «broken more quickly with a sword»;
    /// ROADMAP 20 §3.6): la espada aplica su velocidad de material a
    /// la valla (base ×1.5 — la valla suelta sí misma con cualquier
    /// herramienta). El resto de bloques NO tiene bono de espada.
    #[test]
    fn fase20_fence_sword_bonus() {
        let wood_sword = tool(items::WOODEN_SWORD);
        let dia_sword = tool(items::DIAMOND_SWORD);
        let wood_axe = tool(items::WOODEN_AXE);
        let wood_pick = tool(items::WOODEN_PICKAXE);
        let dia_pick = tool(items::DIAMOND_PICKAXE);
        // Valla (hardness 2.0 relleno): a mano 2.0×1.5 = 3.0 s;
        // espada de madera 3.0/2 = 1.5 s; de diamante 3.0/8 = 0.375 s.
        assert!((break_seconds(blocks::FENCE, None) - 3.0).abs() < 1e-4);
        assert!((break_seconds(blocks::FENCE, Some(&wood_sword)) - 1.5).abs() < 1e-4);
        assert!((break_seconds(blocks::FENCE, Some(&dia_sword)) - 0.375).abs() < 1e-4);
        // «más rápido con espada» que a mano y que el hacha (tool=None
        // — ningún pico/hacha/pala acelera la valla).
        assert!(break_seconds(blocks::FENCE, Some(&wood_sword)) < break_seconds(blocks::FENCE, None));
        assert!((break_seconds(blocks::FENCE, Some(&wood_axe)) - 3.0).abs() < 1e-4);
        // La espada NO acelera otros bloques (obsidiana ya cubierto
        // arriba; tablones = hacha):
        assert!((break_seconds(blocks::OAK_PLANKS, Some(&wood_sword))
            - break_seconds(blocks::OAK_PLANKS, None))
            .abs() < 1e-4);
        // Barras de hierro (hardness 5.0 relleno): sin pico NO
        // cosechan → base ×5 = 25 s; con pico ×1.5/speed.
        assert!((break_seconds(blocks::IRON_BARS, None) - 25.0).abs() < 1e-4);
        assert!((break_seconds(blocks::IRON_BARS, Some(&wood_pick)) - 3.75).abs() < 1e-4);
        assert!((break_seconds(blocks::IRON_BARS, Some(&dia_pick)) - 0.9375).abs() < 1e-4);
        // La espada tampoco acelera las barras (tool=Pickaxe).
        assert!((break_seconds(blocks::IRON_BARS, Some(&dia_sword)) - 25.0).abs() < 1e-4);
        // Panel de vidrio (hardness 0.3 relleno): nunca cosecha
        // (sin drops) → base ×5 = 1.5 s siempre.
        assert!((break_seconds(blocks::GLASS_PANE, None) - 1.5).abs() < 1e-4);
        assert!((break_seconds(blocks::GLASS_PANE, Some(&wood_sword)) - 1.5).abs() < 1e-4);
    }
}
