//! Inventario creativo (mejora 1, 17-dic-2026): catálogo de todos los
//! bloques/ítems obtenibles, categorías, búsqueda por nombre y páginas.
//! Lógica pura (sin OpenGL) para poder testearla; el dibujo/entrada vive en
//! `inventory_ui.rs`.
//!
//! En Minecraft 1.0 el modo creativo tiene un inventario propio con todos
//! los ítems disponibles de forma ilimitada. El catálogo se deriva de las
//! tablas reales del juego (`blocks::BLOCKS` + `items::NON_BLOCK_ITEMS_TABLE`)
//! para que nunca se desincronice al añadir contenido.

use macroquad::prelude::Rect;

use crate::blocks;
use crate::inventory::Slot;
use crate::items;

/// Columnas de la rejilla del catálogo.
pub const COLS: usize = 9;
/// Filas de la rejilla del catálogo.
pub const ROWS: usize = 5;
/// Ítems por página.
pub const PAGE_SIZE: usize = COLS * ROWS;

/// Categorías (pestañas) del inventario creativo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CreativeCategory {
    All,
    Blocks,
    Decoration,
    Redstone,
    Tools,
    Food,
    Alchemy,
    Materials,
}

pub const CATEGORIES: [CreativeCategory; 8] = [
    CreativeCategory::All,
    CreativeCategory::Blocks,
    CreativeCategory::Decoration,
    CreativeCategory::Redstone,
    CreativeCategory::Tools,
    CreativeCategory::Food,
    CreativeCategory::Alchemy,
    CreativeCategory::Materials,
];

impl CreativeCategory {
    pub fn label(self) -> &'static str {
        match self {
            CreativeCategory::All => "Todos",
            CreativeCategory::Blocks => "Bloques",
            CreativeCategory::Decoration => "Decoración",
            CreativeCategory::Redstone => "Redstone",
            CreativeCategory::Tools => "Herramientas",
            CreativeCategory::Food => "Comida",
            CreativeCategory::Alchemy => "Alquimia",
            CreativeCategory::Materials => "Materiales",
        }
    }
}

/// ¿Es un bloque de estado/técnico que no debe aparecer como ítem propio
/// (su forma de ítem es un ID no-bloque 184..=191: polvo de redstone,
/// antorcha, palanca, botón, placas, puerta y repetidor)?
#[inline]
fn is_state_block_id(id: u16) -> bool {
    (36..=95).contains(&id)
}

/// Catálogo completo de ítems obtenibles (IDs de ítem del juego), en orden
/// estable: primero bloques colocables y luego ítems no-bloque de la tabla.
pub fn catalog() -> &'static [u16] {
    use std::sync::OnceLock;
    static CATALOG: OnceLock<Vec<u16>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut out: Vec<u16> = Vec::new();
        // Bloques con forma de ítem: IDs 1..FIRST_NON_BLOCK (los estados
        // técnicos 36..=95 se sustituyen por sus ítems 184..=191).
        for id in 1..items::FIRST_NON_BLOCK {
            if is_state_block_id(id) {
                continue;
            }
            let b = id as u8;
            if blocks::def(b).placeable && items::is_block(id) {
                out.push(id);
            }
        }
        // Ítems no-bloque (herramientas, comida, materiales, pociones,
        // formas de ítem especiales de bloques como puertas/lanas/flores…).
        for def in items::NON_BLOCK_ITEMS_TABLE.iter() {
            if items::valid(def.id) {
                out.push(def.id);
            }
        }
        out
    })
}

/// Categoría de un ítem del catálogo (siempre devuelve una categoría
/// concreta — nunca `All`).
pub fn category_of(item: u16) -> CreativeCategory {
    // Componentes de redstone y raíles/vagonetas.
    if matches!(
        item,
        items::REDSTONE
            | items::REDSTONE_TORCH
            | items::LEVER
            | items::STONE_BUTTON
            | items::WOOD_PRESSURE_PLATE
            | items::STONE_PRESSURE_PLATE
            | items::WOOD_DOOR
            | items::REDSTONE_REPEATER
            | items::MINECART
            | items::MINECART_FURNACE
            | items::MINECART_CHEST
            | items::TNT
            | items::CAULDRON
    ) {
        return CreativeCategory::Redstone;
    }
    if let Some(b) = items::to_block(item) {
        // Bloque subyacente: raíles, menas de redstone o bloque de lapis.
        if matches!(b, 34 | 35 | 96 | 97 | 98 | 99) {
            return CreativeCategory::Redstone;
        }
        // Decoración / iluminación / plantas / muebles.
        if matches!(
            item,
            items::PUMPKIN
                | items::JACK_O_LANTERN
                | items::ROSE
                | items::DANDELION
                | items::FENCE
                | items::IRON_BARS
                | items::GLASS_PANE
                | items::LADDER
                | items::TRAPDOOR
                | items::FENCE_GATE
                | items::CACTUS
                | items::ORANGE_WOOL
                | items::MAGENTA_WOOL
                | items::LIGHT_BLUE_WOOL
                | items::YELLOW_WOOL
                | items::LIME_WOOL
                | items::PINK_WOOL
                | items::GRAY_WOOL
                | items::LIGHT_GRAY_WOOL
                | items::CYAN_WOOL
                | items::PURPLE_WOOL
                | items::BLUE_WOOL
                | items::BROWN_WOOL
                | items::GREEN_WOOL
                | items::RED_WOOL
                | items::BLACK_WOOL
        ) {
            return CreativeCategory::Decoration;
        }
        if matches!(
            b,
            blocks::TORCH
                | blocks::GLASS
                | blocks::BED
                | blocks::BOOKSHELF
                | blocks::JUKEBOX
                | blocks::MUSHROOM_BROWN
                | blocks::MUSHROOM_RED
                | blocks::GLOWSTONE
        ) {
            return CreativeCategory::Decoration;
        }
        // Alquimia: soporte de brewing y nether wart (la tabla de ítems
        // no-bloque añade pociones/ingredientes más abajo).
        if matches!(b, blocks::BREWING_STAND | blocks::NETHER_WART) {
            return CreativeCategory::Alchemy;
        }
        // Bloques de construcción / terreno / minerales / utilidades.
        if item == items::CAKE {
            return CreativeCategory::Food;
        }
        return CreativeCategory::Blocks;
    }
    // No-bloque: herramientas, armas, armadura, utensilios.
    if items::is_tool(item)
        || items::is_hoe(item)
        || items::is_armor(item)
        || matches!(
            item,
            items::BOW
                | items::SHEARS
                | items::FLINT_AND_STEEL
                | items::FISHING_ROD
                | items::BUCKET
                | items::WATER_BUCKET
                | items::LAVA_BUCKET
                | items::MILK_BUCKET
                | items::COMPASS
                | items::CLOCK
        )
    {
        return CreativeCategory::Tools;
    }
    // Comida (incluye peces crudos/cocinados, setas? las setas son bloque).
    if crate::food::is_food(item) {
        return CreativeCategory::Food;
    }
    // Alquimia: pociones, splash, botellas e ingredientes de brewing.
    if items::is_potion(item)
        || items::is_splash_potion(item)
        || matches!(
            item,
            items::GLASS_BOTTLE
                | items::WATER_BOTTLE
                | items::POTION_AWKWARD
                | items::POTION_MUNDANE
                | items::POTION_THICK
                | items::SPIDER_EYE
                | items::GHAST_TEAR
                | items::BLAZE_POWDER
                | items::GLISTERING_MELON
                | items::SUGAR
                | items::FERMENTED_SPIDER_EYE
                | items::MAGMA_CREAM
        )
    {
        return CreativeCategory::Alchemy;
    }
    CreativeCategory::Materials
}

/// Normaliza el texto de búsqueda (minúsculas, sin espacios sobrantes).
pub fn normalize_query(q: &str) -> String {
    q.trim().to_ascii_lowercase()
}

/// Filtra el catálogo por categoría y texto de búsqueda (subcadena del
/// nombre del ítem, sin distinguir mayúsculas). `All` incluye todas las
/// categorías; una consulta vacía no filtra.
pub fn filtered(category: CreativeCategory, query: &str) -> Vec<u16> {
    let q = normalize_query(query);
    catalog()
        .iter()
        .copied()
        .filter(|&id| {
            category == CreativeCategory::All || category_of(id) == category
        })
        .filter(|&id| {
            q.is_empty() || items::name(id).to_ascii_lowercase().contains(&q)
        })
        .collect()
}

/// Número de páginas (mínimo 1, aunque no haya resultados).
pub fn page_count(len: usize) -> usize {
    if len == 0 {
        1
    } else {
        (len + PAGE_SIZE - 1) / PAGE_SIZE
    }
}

/// Ítems visibles en la página `page` (se acota a la última página válida).
pub fn page_items(category: CreativeCategory, query: &str, page: usize) -> Vec<u16> {
    let all = filtered(category, query);
    let pages = page_count(all.len());
    let p = page.min(pages - 1);
    let start = p * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(all.len());
    if start >= all.len() {
        Vec::new()
    } else {
        all[start..end].to_vec()
    }
}

/// Pila que entrega el «pick block» (clic central en creativo) al apuntar
/// a un bloque: su forma de ítem canónica con la pila máxima y la
/// durabilidad llena. `None` si el bloque no tiene forma de ítem.
pub fn pick_block_slot(block: u8) -> Option<Slot> {
    let item = items::item_for_block(block)?;
    Some(Slot {
        item,
        count: items::max_stack(item),
        dur: items::max_durability(item),
        ench: 0,
    })
}

/// Cantidad con la que el catálogo creativo entrega un ítem (pila máxima;
/// herramientas/armaduras/pociones quedan en 1).
#[inline]
pub fn catalog_stack_count(item: u16) -> u8 {
    items::max_stack(item)
}

/// Rectángulos de la interfaz del inventario creativo (geometría pura).
pub struct CreativeLayout {
    pub search: Rect,
    pub tabs: [Rect; 8],
    pub grid: [Rect; PAGE_SIZE],
    pub prev: Rect,
    pub next: Rect,
    pub hotbar: [Rect; 9],
    pub grid_y: f32,
    pub page_y: f32,
    pub hotbar_y: f32,
}

pub const SLOT: f32 = 48.0;
pub const GAP: f32 = 6.0;

/// Calcula la maquetación para una ventana `sw`×`sh` (1280×720 por
/// defecto; también cabe en 1024×600).
pub fn layout(sw: f32, sh: f32) -> CreativeLayout {
    let search = Rect {
        x: (sw - 420.0) / 2.0,
        y: 50.0,
        w: 420.0,
        h: 30.0,
    };
    let n = CATEGORIES.len() as f32;
    let tab_gap = 6.0f32;
    let tab_w = (((sw - 32.0) - tab_gap * (n - 1.0)) / n).min(132.0).max(60.0);
    let total_tabs = n * tab_w + (n - 1.0) * tab_gap;
    let tab_x0 = (sw - total_tabs) / 2.0;
    let tabs = std::array::from_fn(|i| Rect {
        x: tab_x0 + i as f32 * (tab_w + tab_gap),
        y: 88.0,
        w: tab_w,
        h: 28.0,
    });
    let grid_w = COLS as f32 * SLOT + (COLS - 1) as f32 * GAP;
    let grid_h = ROWS as f32 * SLOT + (ROWS - 1) as f32 * GAP;
    let gx0 = (sw - grid_w) / 2.0;
    let grid_y = 132.0f32;
    let grid = std::array::from_fn(|i| {
        let r = i / COLS;
        let c = i % COLS;
        Rect {
            x: gx0 + c as f32 * (SLOT + GAP),
            y: grid_y + r as f32 * (SLOT + GAP),
            w: SLOT,
            h: SLOT,
        }
    });
    let arrow_y = grid_y + (grid_h - SLOT) / 2.0;
    let prev = Rect {
        x: gx0 - SLOT - 10.0,
        y: arrow_y,
        w: SLOT,
        h: SLOT,
    };
    let next = Rect {
        x: gx0 + grid_w + 10.0,
        y: arrow_y,
        w: SLOT,
        h: SLOT,
    };
    let hotbar_y = sh - SLOT - 46.0;
    let hb_x0 = (sw - grid_w) / 2.0;
    let hotbar = std::array::from_fn(|i| Rect {
        x: hb_x0 + i as f32 * (SLOT + GAP),
        y: hotbar_y,
        w: SLOT,
        h: SLOT,
    });
    CreativeLayout {
        search,
        tabs,
        grid,
        prev,
        next,
        hotbar,
        grid_y,
        page_y: grid_y + grid_h + 24.0,
        hotbar_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creative::CreativeCategory::*;

    #[test]
    fn catalog_has_blocks_and_items_and_no_duplicates() {
        let cat = catalog();
        assert!(cat.len() > 230, "catálogo amplio: {}", cat.len());
        let mut sorted = cat.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), cat.len(), "sin IDs duplicados");
        // Incluye bloques normales, herramientas, comida, pociones, lanas.
        for id in [
            blocks::STONE as u16,
            blocks::GRASS_BLOCK as u16,
            items::WOODEN_PICKAXE,
            items::DIAMOND_SWORD,
            items::APPLE,
            items::POTION_SWIFTNESS,
            items::BREAD,
            items::REDSTONE_TORCH,
            items::WOOD_DOOR,
            items::ROSE,
            items::CACTUS,
            items::ORANGE_WOOL,
            items::BLACK_WOOL,
        ] {
            assert!(cat.contains(&id), "falta {} ({})", items::name(id), id);
        }
        // No incluye AIRE ni estados técnicos de redstone/agua.
        assert!(!cat.contains(&0));
        assert!(!cat.contains(&(blocks::WATER_BASE as u16)));
        assert!(!cat.contains(&(blocks::WOOD_DOOR_OPEN_TOP as u16)));
        assert!(!cat.contains(&(blocks::REDSTONE_REPEATER_BASE as u16)));
        // Todos los IDs son válidos y tienen nombre.
        for &id in cat {
            assert!(items::valid(id), "id inválido {}", id);
            assert!(!items::name(id).is_empty());
        }
    }

    #[test]
    fn categories_cover_all_catalog_items() {
        let cat = catalog();
        let mut sum = 0usize;
        for c in CATEGORIES {
            if c == All {
                continue;
            }
            let items_c = filtered(c, "");
            for id in &items_c {
                assert_eq!(category_of(*id), c, "{} en {:?}", items::name(*id), c);
            }
            sum += items_c.len();
        }
        assert_eq!(sum, cat.len(), "cada ítem en exactamente una categoría");
        assert_eq!(filtered(All, "").len(), cat.len());
        // Categorías clave con contenido representativo.
        assert!(filtered(Tools, "").contains(&items::DIAMOND_PICKAXE));
        assert!(filtered(Food, "").contains(&items::BREAD));
        assert!(filtered(Redstone, "").contains(&items::REDSTONE_REPEATER));
        assert!(filtered(Alchemy, "").contains(&items::POTION_SWIFTNESS));
        assert!(filtered(Decoration, "").contains(&(blocks::TORCH as u16)));
        assert!(filtered(Blocks, "").contains(&(blocks::STONE as u16)));
    }

    #[test]
    fn search_filters_by_name_and_is_case_insensitive() {
        let all = filtered(All, "  PICKAXE ");
        assert!(all.len() >= 4, "picos: {}", all.len());
        for id in &all {
            assert!(items::name(*id).to_ascii_lowercase().contains("pickaxe"));
        }
        assert!(all.contains(&items::DIAMOND_PICKAXE));
        assert!(filtered(All, "pico").is_empty());
        let wool = filtered(All, "wool");
        assert!(wool.len() >= 16, "lanas: {}", wool.len());
        // La categoría también filtra: "gold" en Tools solo herramientas.
        let gold_tools = filtered(Tools, "gold");
        assert!(!gold_tools.is_empty());
        for id in gold_tools {
            assert!(category_of(id) == Tools);
            assert!(items::name(id).to_ascii_lowercase().contains("gold"));
        }
        // Sin resultados => 1 página vacía.
        assert!(filtered(All, "zzzz-no-existe").is_empty());
        assert_eq!(page_count(0), 1);
        assert!(page_items(All, "zzzz-no-existe", 0).is_empty());
    }

    #[test]
    fn pages_partition_catalog_without_loss() {
        let all = filtered(All, "");
        let pages = page_count(all.len());
        let mut seen = Vec::new();
        for p in 0..pages {
            let chunk = page_items(All, "", p);
            assert!(chunk.len() <= PAGE_SIZE);
            if p + 1 < pages {
                assert_eq!(chunk.len(), PAGE_SIZE);
            }
            seen.extend(chunk);
        }
        assert_eq!(seen, all);
        // Página fuera de rango se acota a la última.
        assert_eq!(page_items(All, "", 9999), page_items(All, "", pages - 1));
        // Stack entregado: bloques 64, herramientas 1, pociones 1.
        assert_eq!(catalog_stack_count(blocks::STONE as u16), 64);
        assert_eq!(catalog_stack_count(items::DIAMOND_PICKAXE), 1);
        assert_eq!(catalog_stack_count(items::POTION_SWIFTNESS), 1);
    }

    #[test]
    fn pick_block_returns_full_stack_with_item_form() {
        let stone = pick_block_slot(blocks::STONE).expect("Stone obtenible");
        assert_eq!(stone.item, blocks::STONE as u16);
        assert_eq!(stone.count, 64);
        let door = pick_block_slot(blocks::WOOD_DOOR_OPEN_TOP).expect("puerta abierta");
        assert_eq!(door.item, items::WOOD_DOOR);
        assert_eq!(door.count, items::max_stack(items::WOOD_DOOR));
        let torch = pick_block_slot(blocks::REDSTONE_TORCH_ON).expect("antorcha");
        assert_eq!(torch.item, items::REDSTONE_TORCH);
        let pick = pick_block_slot(blocks::IRON_ORE).expect("mena");
        assert_eq!(pick.item, blocks::IRON_ORE as u16);
        assert_eq!(pick.count, 64);
        // Bloques técnicos sin forma de ítem: no hay pick block.
        assert!(pick_block_slot(blocks::WATER_BASE).is_none());
        assert!(pick_block_slot(blocks::FARMLAND_DRY).is_none());
        assert!(pick_block_slot(0).is_none());
    }

    #[test]
    fn layout_fits_1280x720_and_1024x600() {
        for (sw, sh) in [(1280.0f32, 720.0f32), (1024.0, 600.0)] {
            let l = layout(sw, sh);
            for r in l.tabs.iter().chain(l.grid.iter()).chain(l.hotbar.iter()) {
                assert!(r.x >= 0.0 && r.x + r.w <= sw, "x fuera: {:?}", r);
                assert!(r.y >= 0.0 && r.y + r.h <= sh, "y fuera: {:?}", r);
            }
            // Búsqueda, pestañas, rejilla, paginación y hotbar sin solapes.
            assert!(l.search.y + l.search.h <= l.tabs[0].y);
            assert!(l.tabs[0].y + l.tabs[0].h <= l.grid_y);
            let last_grid = l.grid[PAGE_SIZE - 1];
            assert!(l.page_y > last_grid.y + last_grid.h);
            assert!(l.hotbar_y > l.page_y);
            assert!(l.hotbar[8].x + l.hotbar[8].w <= sw);
            assert!(l.prev.x < l.grid[0].x && l.next.x > l.grid[COLS - 1].x);
            // En 1024 las 8 pestañas caben.
            assert!(l.tabs[7].x + l.tabs[7].w <= sw);
        }
    }
}
