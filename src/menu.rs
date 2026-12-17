//! Menús del juego (Fase 2 del roadmap): menú principal, menú de pausa
//! (tecla Esc, wiki Game Menu) y pantalla de opciones (sensibilidad del
//! ratón y FOV), con navegación por teclado (W/S/flechas, Enter/Esc) y por
//! ratón (hover + clic). La lógica de acciones es pura y testeable sin GL;
//! el dibujo y la lectura de entrada usan macroquad.

use macroquad::prelude::*;

use crate::save;
use crate::world::Dim;

/// Pantallas del juego. El juego solo procesa física/entrada de mundo en
/// [`Screen::Playing`]; el resto son overlays 2D con el mundo congelado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    /// Menú principal al arrancar: Jugar / Continuar / Opciones / Salir.
    MainMenu,
    /// Juego activo (incluye la pantalla de muerte como overlay).
    Playing,
    /// Menú de pausa (Esc): volver, opciones, guardar y salir, salir.
    Paused,
    /// Opciones (desde el menú principal o la pausa): sensibilidad y FOV.
    Options,
    /// Inventario del jugador (tecla E, Fase 4; wiki Inventory). El mundo
    /// queda congelado mientras está abierto.
    Inventory,
    /// Mesa de trabajo (Fase 5; wiki Crafting Table): rejilla 3x3. Se abre
    /// con el clic derecho sobre un bloque Crafting Table.
    CraftingTable,
    /// Horno (Fase 7; wiki Furnace): ranuras de entrada/combustible/salida,
    /// medida de llama y flecha de progreso. Se abre con el clic derecho
    /// sobre un bloque Furnace. Los hornos SIGUEN PROCESANDO mientras la
    /// GUI está abierta (el mundo resto queda congelado).
    Furnace,
    /// Cofre (Fase 12C; wiki Chest / Minecart with Chest): rejilla de 27
    /// ranuras. Se abre con el clic derecho sobre un bloque Chest o sobre
    /// una vagoneta con cofre (wiki: "an interface the same as a
    /// Chest's"). El mundo queda congelado mientras está abierta.
    Chest,
    /// Mesa de encantamiento (Fase 15A; wiki Enchanting): ranura de ítem
    /// (solo espada/pico/hacha/pala) + 3 opciones con nombre alienígena y
    /// nivel verde + inventario del jugador. Se abre con el clic derecho
    /// sobre un bloque Enchantment Table. El mundo queda congelado
    /// mientras está abierta.
    EnchantingTable,
    /// Mesa de brewing (Fase 15B; wiki Brewing Stand): 1 ranura de
    /// reactivo arriba + 3 de botellas abajo, burbujas animadas y barra
    /// de flecha de progreso. Se abre con el clic derecho sobre un
    /// bloque Brewing Stand. La mesa SIGUE DESTILANDO mientras la GUI
    /// está abierta (mismo criterio que el horno — wiki: la flecha se
    /// ve llenarse mientras se espera).
    BrewingStand,
    /// Créditos del End (Fase 14C; wiki The End): al pisar el portal de
    /// salida del End se muestra el texto final. El mundo queda
    /// congelado; Espacio/Enter/clic lo salta y el jugador vuelve al
    /// spawn del Overworld. OJO: el texto es ORIGINAL — el End Poem de
    /// Mojang es un asset del juego y no se distribuye (simplificación
    /// documentada en el ROADMAP 14C: también se recorta su duración).
    Credits,
    /// Fin de juego hardcore (Fase 17A; wiki Hardcore): «When the player
    /// dies, the game over screen only offers a button to delete the
    /// world save instead of survival mode's Respawn or Title menu
    /// buttons» — overlay oscuro + UN botón («Borrar el mundo»). SIN
    /// botón de respawn NI de menú de título (salir = cerrar la
    /// ventana; documentado). El mundo queda congelado detrás.
    GameOver,
    /// Árbol de logros (Fase 17D; wiki Achievement): rejilla de
    /// iconos con líneas de prerrequisito. Se abre desde el botón
    /// «Logros» del menú de pausa; Esc/«Volver» vuelve a la PAUSA
    /// (la wiki 2011 no especifica la tecla de acceso — fill-in
    /// documentado en ROADMAP 17D §5). El mundo queda congelado.
    Achievements,
    /// Corrección A1 (fiel al espíritu de la selección de mundo de
    /// Java 1.0, donde crear un mundo no pisa otro existente): pantalla
    /// de confirmación que aparece al pulsar «Jugar — nuevo mundo» o
    /// «Jugar — mundo hardcore» desde el menú principal cuando YA hay
    /// una partida guardada. Dos botones: «Sobrescribir y jugar» y
    /// «Cancelar» (seleccionado por defecto para evitar Enter-Enter
    /// accidentales). Esc también cancela. Solo la activa la entrada
    /// interactiva (teclado/ratón); el comando IA `menu play` sigue
    /// llamando a `apply_action(Play)` directamente.
    ConfirmOverwrite,
}

impl Screen {
    /// Nombre corto para el reporte de estado de la IA.
    pub fn name(self) -> &'static str {
        match self {
            Screen::MainMenu => "menu",
            Screen::Playing => "playing",
            Screen::Paused => "paused",
            Screen::Options => "options",
            Screen::Inventory => "inventory",
            Screen::CraftingTable => "crafting",
            Screen::Furnace => "furnace",
            Screen::Chest => "chest",
            Screen::EnchantingTable => "enchanting",
            Screen::BrewingStand => "brewing",
            Screen::Credits => "credits",
            // Fase 17A: el campo "screen" de STATE expone "game_over".
            Screen::GameOver => "game_over",
            // Fase 17D: el árbol de logros se abre desde la pausa.
            Screen::Achievements => "achievements",
            // Corrección A1: confirmación de sobrescritura al «Jugar».
            Screen::ConfirmOverwrite => "confirm",
        }
    }
}

/// Acciones de menú (independientes de la pantalla que las origina).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    None,
    /// Jugar: mundo nuevo en supervivencia.
    Play,
    /// Mejora 1 (17-dic-2026): jugar un mundo nuevo en MODO CREATIVO
    /// (vuelo con F, invulnerable, bloques infinitos, sin hambre).
    PlayCreative,
    /// Fase 17A (wiki Hardcore): jugar un mundo hardcore (variante de
    /// Survival sin respawn). Sobrescribe la ranura única igual que
    /// `Play` (comportamiento ya establecido; documentado).
    PlayHardcore,
    /// Fase 17A (wiki Hardcore): SOLO desde la pantalla de fin de
    /// juego — borra el archivo de guardado (`boot.save_path`) y
    /// vuelve al menú principal. «the game over screen only offers a
    /// button to delete the world save».
    DeleteWorld,
    /// Continuar: cargar el mundo guardado.
    Continue,
    /// Abrir Opciones (recuerda a dónde volver).
    OpenOptions,
    /// Volver desde Opciones a la pantalla de origen.
    BackFromOptions,
    /// Salir de la aplicación.
    QuitApp,
    /// Volver al juego desde la pausa.
    Resume,
    /// Guardar el mundo y salir.
    SaveAndQuit,
    /// Salir sin guardar.
    QuitNoSave,
    /// Fase 17D (wiki Achievement): abrir el árbol de logros desde la
    /// pausa («Logros»). La wiki 2011 no especifica la vía de acceso
    /// — el botón de pausa es el fill-in documentado (ROADMAP 17D §5).
    OpenAchievements,
    /// Fase 17D: volver de la pantalla de logros a la PAUSA (Esc o el
    /// botón «Volver» del árbol).
    BackFromAchievements,
    SensDown,
    SensUp,
    FovDown,
    FovUp,
    /// Optimización (17-dic-2026): límite de FPS del bucle (30/60/120/
    /// ilimitado) y escala de render del mundo (50/75/100 %).
    FpsDown,
    FpsUp,
    ScaleDown,
    ScaleUp,
    /// Mejora 2 (wiki Difficulty): ciclar Pacífico → Fácil → Normal → Difícil.
    DifficultyCycle,
    /// Corrección A1: el jugador confirmó en `Screen::ConfirmOverwrite`
    /// que quiere empezar un mundo nuevo aunque exista una partida
    /// guardada. Crea el mundo (normal o hardcore según
    /// `Boot::pending_hardcore`).
    ConfirmNewWorld,
    /// Corrección A1: cancelar la confirmación y volver al menú principal
    /// sin tocar el guardado.
    CancelConfirm,
}

/// Botón del menú: etiqueta y acción.
#[derive(Clone, Copy)]
pub struct MenuButton {
    pub label: &'static str,
    pub action: MenuAction,
}

/// Geometría de los botones (ancho/alto/sepación) y posición del botón `i`.
const BTN_W: f32 = 340.0;
const BTN_H: f32 = 42.0;
const BTN_GAP: f32 = 12.0;

/// Lista de botones de la pantalla dada. El menú principal solo muestra
/// "Continuar" si existe un archivo de guardado.
pub fn buttons_for(screen: Screen, save_exists: bool) -> Vec<MenuButton> {
    match screen {
        Screen::MainMenu => {
            // Corrección B1: se usa el separador «·» (presente en la
            // fuente por defecto) en lugar de la raya «—» (glifo ausente
            // que se pintaba como recuadro □).
            let mut v = vec![MenuButton {
                label: "Jugar · nuevo mundo",
                action: MenuAction::Play,
            }];
            // Fase 17A (wiki Hardcore trivia): «In the world selection
            // screen, Hardcore mode is written in red» — el clon no
            // tiene selección de mundos (ranura única), así que el
            // label del ítem hardcore va en ROJO (fiel al espíritu;
            // documentado).
            v.push(MenuButton {
                label: "Jugar · mundo creativo",
                action: MenuAction::PlayCreative,
            });
            v.push(MenuButton {
                label: "Jugar · mundo hardcore",
                action: MenuAction::PlayHardcore,
            });
            if save_exists {
                v.push(MenuButton {
                    label: "Continuar mundo guardado",
                    action: MenuAction::Continue,
                });
            }
            v.push(MenuButton {
                label: "Opciones",
                action: MenuAction::OpenOptions,
            });
            v.push(MenuButton {
                label: "Salir",
                action: MenuAction::QuitApp,
            });
            v
        }
        Screen::Paused => vec![
            MenuButton {
                label: "Volver al juego",
                action: MenuAction::Resume,
            },
            MenuButton {
                label: "Opciones",
                action: MenuAction::OpenOptions,
            },
            // Fase 17D (wiki Achievement): el botón «Logros» abre el
            // árbol. Posición fiel al menú de pausa vanilla Beta 1.9 /
            // 1.0 (tras Opciones, antes de Guardar y salir).
            MenuButton {
                label: "Logros",
                action: MenuAction::OpenAchievements,
            },
            MenuButton {
                label: "Guardar y salir",
                action: MenuAction::SaveAndQuit,
            },
            MenuButton {
                label: "Salir sin guardar",
                action: MenuAction::QuitNoSave,
            },
        ],
        Screen::Options => vec![
            // Corrección B1: signo menos ASCII «-» (el «−» U+2212 no
            // existe en la fuente por defecto y salía como recuadro □).
            MenuButton {
                label: "Sensibilidad -",
                action: MenuAction::SensDown,
            },
            MenuButton {
                label: "Sensibilidad +",
                action: MenuAction::SensUp,
            },
            MenuButton {
                label: "FOV -",
                action: MenuAction::FovDown,
            },
            MenuButton {
                label: "FOV +",
                action: MenuAction::FovUp,
            },
            MenuButton {
                label: "Límite FPS -",
                action: MenuAction::FpsDown,
            },
            MenuButton {
                label: "Límite FPS +",
                action: MenuAction::FpsUp,
            },
            MenuButton {
                label: "Escala render -",
                action: MenuAction::ScaleDown,
            },
            MenuButton {
                label: "Escala render +",
                action: MenuAction::ScaleUp,
            },
            MenuButton {
                label: "Dificultad: Normal",
                action: MenuAction::DifficultyCycle,
            },
            MenuButton {
                label: "Volver",
                action: MenuAction::BackFromOptions,
            },
        ],
        // Corrección A1: confirmación antes de crear un mundo nuevo si
        // ya existe una partida guardada. El botón seguro («Cancelar»)
        // es el seleccionado por defecto (ver `interactive_menu_step`).
        Screen::ConfirmOverwrite => vec![
            MenuButton {
                label: "Sobrescribir y jugar",
                action: MenuAction::ConfirmNewWorld,
            },
            MenuButton {
                label: "Cancelar",
                action: MenuAction::CancelConfirm,
            },
        ],
        // Fase 17A (wiki Hardcore): el fin de juego OFFRECE UN ÚNICO
        // botón — «only offers a button to delete the world save
        // instead of survival mode's Respawn or Title menu buttons».
        Screen::GameOver => vec![MenuButton {
            label: "Borrar el mundo",
            action: MenuAction::DeleteWorld,
        }],
        Screen::Playing
        | Screen::Inventory
        | Screen::CraftingTable
        | Screen::Furnace
        | Screen::Chest
        // Fase 14C: los créditos se dibujan desde main.rs (texto
        // original) y se saltan con Espacio/Enter/clic.
        // Fase 15A: la mesa de encantamiento se dibuja desde
        // inventory_ui::draw_enchanting. Fase 15B: la mesa de brewing
        // desde inventory_ui::draw_brewing.
        // Fase 17D: el árbol de logros se dibuja desde
        // achievements::draw_tree y procesa su propia entrada
        // (handle_tree_input: Esc vuelve a la pausa).
        | Screen::EnchantingTable
        | Screen::BrewingStand
        | Screen::Credits
        | Screen::Achievements => Vec::new(),
    }
}

/// Optimización (17-dic-2026): valores seleccionables del límite de
/// FPS (0 = ilimitado; por defecto 60 como [`crate::TARGET_FPS`]) y de
/// la escala de render del mundo 3D (porcentaje del tamaño de ventana).
pub const FPS_LEVELS: [u32; 4] = [30, 60, 120, 0];
pub const RENDER_SCALE_LEVELS: [u32; 3] = [50, 75, 100];

/// Siguiente/anterior límite de FPS en [`FPS_LEVELS`]; los valores
/// desconocidos se tratan como el índice de 60.
pub fn fps_limit_step(current: u32, up: bool) -> u32 {
    let idx = FPS_LEVELS.iter().position(|&v| v == current).unwrap_or(1);
    let next = if up {
        (idx + 1).min(FPS_LEVELS.len() - 1)
    } else {
        idx.saturating_sub(1)
    };
    FPS_LEVELS[next]
}

/// Siguiente/anterior porcentaje de [`RENDER_SCALE_LEVELS`].
pub fn render_scale_step(current: u32, up: bool) -> u32 {
    let idx = RENDER_SCALE_LEVELS
        .iter()
        .position(|&v| v == current)
        .unwrap_or(RENDER_SCALE_LEVELS.len() - 1);
    let next = if up {
        (idx + 1).min(RENDER_SCALE_LEVELS.len() - 1)
    } else {
        idx.saturating_sub(1)
    };
    RENDER_SCALE_LEVELS[next]
}

/// Texto del límite de FPS para la pantalla de opciones (0 = «Ilimitado»).
pub fn fps_limit_label(limit: u32) -> String {
    if limit == 0 {
        "Ilimitado".to_string()
    } else {
        limit.to_string()
    }
}

/// Rectángulo del botón `i` de `n` centrados verticalmente en la pantalla.
/// En ventanas bajas (p. ej. 1024×600, pantalla completa en portátiles o
/// ventana redimensionada) con muchos botones (Opciones: 10) el reparto
/// normal dejaría el título cortado por arriba: se compactan alto y
/// separación para que título, subtítulo, botones y ayuda sigan cabiendo.
pub fn button_rect(i: usize, n: usize, sw: f32, sh: f32) -> Rect {
    let total = n as f32 * BTN_H + (n.saturating_sub(1)) as f32 * BTN_GAP;
    let normal_y0 = (sh - total) / 2.0 + 20.0;
    let (h, gap, y0) = if normal_y0 < 108.0 && n > 0 {
        let h = 36.0f32;
        let gap = 8.0f32;
        (h, gap, 112.0f32)
    } else {
        (BTN_H, BTN_GAP, normal_y0)
    };
    Rect {
        x: (sw - BTN_W) / 2.0,
        y: y0 + i as f32 * (h + gap),
        w: BTN_W,
        h,
    }
}

/// Corrección B3: línea base del título (fuente 52 px) calculada a partir
/// del borde superior REAL del primer botón, para que el título nunca lo
/// pise (antes se usaba `sh/2 - 110`, que con 5 botones u Opciones quedaba
/// dentro del botón). Con subtítulo se sube más para dejarle sitio.
pub fn title_baseline(first_button_y: f32, has_sub: bool) -> f32 {
    if has_sub {
        first_button_y - 56.0
    } else {
        first_button_y - 24.0
    }
}

/// Corrección B3: línea base del subtítulo (valores de Opciones, aviso de
/// confirmación o contexto de Game Over): justo encima del primer botón y
/// por debajo del título. Antes estaba en `sh/2 - 72` y el primer botón la
/// tapaba por completo.
pub fn subtitle_baseline(first_button_y: f32) -> f32 {
    first_button_y - 18.0
}

/// Corrección B1/A1/C6: texto de ayuda inferior según la pantalla. Game
/// Over tiene ayuda propia (el teclado está desactivado a propósito y Esc
/// no hace nada: solo vale el clic en «Borrar el mundo»). Todas las cadenas
/// evitan «—» y «−» (glifos ausentes en la fuente por defecto).
pub fn menu_hint(screen: Screen) -> &'static str {
    match screen {
        Screen::GameOver => "Haz clic en «Borrar el mundo» para eliminar la partida y volver al menú",
        Screen::ConfirmOverwrite => "W/S o ratón: seleccionar · Enter o clic: activar · Esc: cancelar",
        _ => "W/S o ratón: seleccionar · Enter o clic: activar · Esc: volver",
    }
}

/// Corrección A1: ¿la acción elegida en el menú interactivo debe pasar
/// antes por la pantalla de confirmación de sobrescritura? Solo al pulsar
/// «Jugar» (normal o hardcore) desde el menú principal existiendo ya una
/// partida guardada. El comando IA `menu play` no pasa por aquí.
pub fn needs_overwrite_confirm(screen: Screen, action: MenuAction, save_exists: bool) -> bool {
    screen == Screen::MainMenu
        && save_exists
        && matches!(
            action,
            MenuAction::Play | MenuAction::PlayCreative | MenuAction::PlayHardcore
        )
}

/// Corrección A1: envoltorio de `handle_menu_input` para la entrada
/// INTERACTIVA (teclado/ratón del bucle principal). Si el jugador pulsa
/// «Jugar — nuevo mundo» o «Jugar — mundo hardcore» habiendo guardado,
/// no arranca el mundo: abre `Screen::ConfirmOverwrite` con «Cancelar»
/// preseleccionado (`menu_sel = 1`) y recuerda si era hardcore. El resto
/// de acciones se devuelven tal cual para `apply_action`.
pub fn interactive_menu_step(boot: &mut crate::Boot) -> MenuAction {
    let action = handle_menu_input(boot);
    let save_exists = save::save_exists(&boot.save_path);
    if needs_overwrite_confirm(boot.screen, action, save_exists) {
        boot.pending_hardcore = action == MenuAction::PlayHardcore;
        boot.pending_creative = action == MenuAction::PlayCreative;
        boot.screen = Screen::ConfirmOverwrite;
        boot.menu_sel = 1; // «Cancelar»: evita Enter-Enter accidentales.
        return MenuAction::None;
    }
    action
}

/// Dibuja la pantalla de menú correspondiente (encima del mundo ya dibujado).
/// El menú principal cubre todo con fondo opaco; pausa/opciones oscurecen la
/// vista del juego.
pub fn draw_menu(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    let buttons = buttons_for(boot.screen, save::save_exists(&boot.save_path));

    match boot.screen {
        Screen::MainMenu => {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.04, 0.05, 0.08, 1.0));
        }
        Screen::Paused | Screen::Options | Screen::ConfirmOverwrite => {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));
        }
        // Fase 17A (wiki Hardcore): el fin de juego oscurece MÁS que la
        // pausa (el mundo muerto queda apenas tras un telón negro).
        Screen::GameOver => {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.78));
        }
        // El inventario (Fase 4), la mesa de trabajo (Fase 5), el horno
        // (Fase 7), el cofre (Fase 12C), la mesa de encantamiento (Fase
        // 15A), la mesa de brewing (Fase 15B) y los créditos del End
        // (Fase 14C) se dibujan desde main.rs con su propia UI. Fase
        // 17D: el árbol de logros desde achievements::draw_tree.
        Screen::Playing
        | Screen::Inventory
        | Screen::CraftingTable
        | Screen::Furnace
        | Screen::Chest
        | Screen::EnchantingTable
        | Screen::BrewingStand
        | Screen::Credits
        | Screen::Achievements => return,
    }

    // Título.
    let title = match boot.screen {
        Screen::MainMenu => "Minecraft básico",
        Screen::Paused => "Menú de pausa",
        Screen::Options => "Opciones",
        // Corrección A1: confirmación antes de pisar la partida guardada.
        Screen::ConfirmOverwrite => "Sobrescribir la partida",
        // Fase 17A (wiki Hardcore): fin de juego — texto ORIGINAL.
        Screen::GameOver => "¡Has muerto!",
        Screen::Playing
        | Screen::Inventory
        | Screen::CraftingTable
        | Screen::Furnace
        | Screen::Chest
        | Screen::EnchantingTable
        | Screen::BrewingStand
        | Screen::Credits
        | Screen::Achievements => return,
    };
    // Corrección B3: título y subtítulo se colocan POR ENCIMA del primer
    // botón real (antes el título lo pisaba con 5 botones y el subtítulo
    // de valores quedaba oculto debajo del primer botón).
    let n = buttons.len();
    let first_y = if n > 0 {
        button_rect(0, n, sw, sh).y
    } else {
        sh / 2.0
    };
    let has_sub = matches!(
        boot.screen,
        Screen::Options | Screen::ConfirmOverwrite | Screen::GameOver
    );
    let tw = measure_text(title, None, 52, 1.0).width;
    draw_text(
        title,
        (sw - tw) / 2.0,
        title_baseline(first_y, has_sub),
        52.0,
        WHITE,
    );

    // Subtítulos: valores de Opciones (visibles), contexto de la
    // confirmación de sobrescritura y aviso de hardcore en Game Over.
    let (sub, sub_size, sub_col): (Option<String>, u16, Color) = match boot.screen {
        Screen::Options => (
            Some(format!(
                "Sens: x{:.2}  ·  FOV: {:.0}°  ·  FPS: {}  ·  Escala: {}%  ·  Dificultad: {}",
                boot.sens_mult,
                boot.fov_deg,
                fps_limit_label(boot.fps_limit),
                boot.render_scale_pct,
                boot.player.difficulty.label()
            )),
            18,
            Color::new(0.82, 0.82, 0.82, 1.0),
        ),
        Screen::ConfirmOverwrite => (
            Some(
                "Se reemplazará la partida guardada al guardar (copia en mundo.mcworld.bak)"
                    .to_string(),
            ),
            18,
            Color::new(0.85, 0.85, 0.85, 1.0),
        ),
        Screen::GameOver => (
            Some("Este mundo es hardcore: no hay respawn".to_string()),
            20,
            Color::new(0.9, 0.3, 0.3, 1.0),
        ),
        _ => (None, 20, Color::new(0.8, 0.8, 0.8, 1.0)),
    };
    if let Some(sub) = sub {
        let stw = measure_text(&sub, None, sub_size, 1.0).width;
        draw_text(
            &sub,
            (sw - stw) / 2.0,
            subtitle_baseline(first_y),
            sub_size as f32,
            sub_col,
        );
    }

    // Botones.
    for (i, b) in buttons.iter().enumerate() {
        let r = button_rect(i, n, sw, sh);
        let selected = i == boot.menu_sel;
        let bg = if selected {
            Color::new(0.35, 0.42, 0.5, 1.0)
        } else {
            Color::new(0.13, 0.13, 0.15, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        if selected {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
        }
        let dyn_label = if b.action == MenuAction::DifficultyCycle {
            format!("Dificultad: {}", boot.player.difficulty.label())
        } else {
            b.label.to_string()
        };
        let tw = measure_text(&dyn_label, None, 20, 1.0).width;
        // Fase 17A (wiki Hardcore trivia): los labels hardcore van en
        // ROJO (fiel a «Hardcore mode is written in red»).
        let label_color = match b.action {
            MenuAction::PlayHardcore | MenuAction::DeleteWorld => {
                Color::new(0.9, 0.25, 0.25, 1.0)
            }
            _ => {
                if selected {
                    WHITE
                } else {
                    Color::new(0.85, 0.85, 0.85, 1.0)
                }
            }
        };
        draw_text(
            &dyn_label,
            r.x + (r.w - tw) / 2.0,
            r.y + r.h / 2.0 + 7.0,
            20.0,
            label_color,
        );
    }

    // Corrección A2: error de carga visible en el menú principal (p. ej.
    // guardado corrupto o truncado), debajo de los botones. Antes solo se
    // imprimía en la consola y la pantalla no daba ninguna explicación.
    if boot.screen == Screen::MainMenu {
        if let Some(msg) = &boot.menu_error {
            if n > 0 {
                let last = button_rect(n - 1, n, sw, sh);
                let lines = wrap_text(msg, 880.0, 18);
                let col = Color::new(0.98, 0.45, 0.4, 1.0);
                let mut y = last.y + last.h + 30.0;
                for line in lines {
                    let lw = measure_text(&line, None, 18, 1.0).width;
                    draw_text(&line, (sw - lw) / 2.0, y, 18.0, col);
                    y += 24.0;
                }
            }
        }
    }

    // Ayuda de navegación (específica de Game Over / confirmación).
    let hint = menu_hint(boot.screen);
    let hw = measure_text(hint, None, 15, 1.0).width;
    draw_text(
        hint,
        (sw - hw) / 2.0,
        sh - 24.0,
        15.0,
        Color::new(1.0, 1.0, 1.0, 0.5),
    );
}

/// Parte `text` en líneas de como máximo `max_w` píxeles (fuente `size`)
/// para mensajes de error del menú. Respeta los espacios entre palabras.
fn wrap_text(text: &str, max_w: f32, size: u16) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let candidate = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{} {}", cur, word)
        };
        if !cur.is_empty() && measure_text(&candidate, None, size, 1.0).width > max_w {
            lines.push(cur);
            cur = word.to_string();
        } else {
            cur = candidate;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Lee la entrada de menús (teclado + ratón) y devuelve la acción elegida.
/// Mut `menu_sel` (resalta el botón bajo el ratón).
pub fn handle_menu_input(boot: &mut crate::Boot) -> MenuAction {
    let sw = screen_width();
    let sh = screen_height();
    let buttons = buttons_for(boot.screen, save::save_exists(&boot.save_path));
    if buttons.is_empty() {
        return MenuAction::None;
    }
    if boot.menu_sel >= buttons.len() {
        boot.menu_sel = buttons.len() - 1;
    }
    let n = buttons.len();

    // --- Teclado ---
    if is_key_pressed(KeyCode::W) || is_key_pressed(KeyCode::Up) {
        boot.menu_sel = (boot.menu_sel + n - 1) % n;
    }
    if is_key_pressed(KeyCode::S) || is_key_pressed(KeyCode::Down) {
        boot.menu_sel = (boot.menu_sel + 1) % n;
    }
    let mut action = MenuAction::None;
    // Fase 17A: en el fin de juego hardcore el teclado NO activa el
    // botón (solo ratón) — el jugador puede tener Espacio pulsado al
    // morir (saltar) y un Enter/Space fantasma borraría el mundo sin
    // querer. «only offers a button to delete the world save».
    if (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space))
        && boot.screen != Screen::GameOver
    {
        action = buttons[boot.menu_sel].action;
    }
    if is_key_pressed(KeyCode::Escape) {
        action = match boot.screen {
            Screen::MainMenu => MenuAction::QuitApp,
            Screen::Paused => MenuAction::Resume,
            Screen::Options => MenuAction::BackFromOptions,
            // Corrección A1: Esc en la confirmación = cancelar (volver al
            // menú principal sin tocar la partida guardada).
            Screen::ConfirmOverwrite => MenuAction::CancelConfirm,
            // El inventario, la mesa de trabajo, el horno, el cofre, la
            // mesa de encantamiento, la mesa de brewing y los créditos
            // del End procesan su propia entrada (E/Esc/Espacio cierran).
            // Fase 17A: el fin de juego hardcore NO tiene Esc — la
            // única salida es el botón («only offers a button to delete
            // the world save») o cerrar la ventana (documentado).
            // Fase 17D: el árbol de logros también procesa su propia
            // entrada (Esc → pausa vía achievements::handle_tree_input).
            Screen::Playing
            | Screen::Inventory
            | Screen::CraftingTable
            | Screen::Furnace
            | Screen::Chest
            | Screen::EnchantingTable
            | Screen::BrewingStand
            | Screen::Credits
            | Screen::GameOver
            | Screen::Achievements => MenuAction::None,
        };
    }

    // --- Ratón: hover resalta, clic activa ---
    let (mx, my) = mouse_position();
    for (i, b) in buttons.iter().enumerate() {
        let r = button_rect(i, n, sw, sh);
        if mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h {
            boot.menu_sel = i;
            if is_mouse_button_pressed(MouseButton::Left) {
                action = b.action;
            }
        }
    }
    if action != MenuAction::None {
        boot.audio.play_cue(crate::audio::AudioCue::MenuClick);
    }
    action
}

/// Aplica una acción de menú al estado del juego. `quit` se pone a true para
/// salir de la aplicación. Las acciones de mundo ("Jugar", "Continuar",
/// "Guardar y salir") llaman a las funciones de `main.rs`.
pub fn apply_action(boot: &mut crate::Boot, action: MenuAction, quit: &mut bool) {
    match action {
        MenuAction::None => {}
        MenuAction::Play => {
            boot.menu_error = None;
            crate::start_new_world(boot, false);
        }
        // Mejora 1: «Jugar — mundo creativo» — mundo nuevo en modo
        // Creativo (el modo viaja en el guardado como cualquier otro).
        MenuAction::PlayCreative => {
            boot.menu_error = None;
            crate::start_new_world_mode(
                boot,
                false,
                crate::player::GameMode::Creative,
            );
        }
        // Fase 17A (wiki Hardcore): «Jugar — mundo hardcore» — misma
        // ranura única (sobrescribe el archivo al guardar), mundo SIN
        // respawn.
        MenuAction::PlayHardcore => {
            boot.menu_error = None;
            crate::start_new_world(boot, true);
        }
        // Corrección A1: el jugador confirmó en `ConfirmOverwrite` que
        // quiere empezar un mundo nuevo existiendo guardado. Se crea el
        // mundo pedido (normal, creativo o hardcore) y, al guardar,
        // `save_world` conservará la partida anterior en `.bak`.
        MenuAction::ConfirmNewWorld => {
            boot.menu_error = None;
            let hc = boot.pending_hardcore;
            let creative = boot.pending_creative && !hc;
            crate::start_new_world_mode(
                boot,
                hc,
                if creative {
                    crate::player::GameMode::Creative
                } else {
                    crate::player::GameMode::Survival
                },
            );
        }
        // Corrección A1: cancelar la confirmación: vuelta al menú principal
        // sin tocar el guardado.
        MenuAction::CancelConfirm => {
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
            boot.pending_hardcore = false;
            boot.pending_creative = false;
        }
        // Fase 17A (wiki Hardcore): botón único del fin de juego —
        // BORRA el archivo de guardado y vuelve al menú principal. El
        // mundo en memoria queda inaccesible (el menú principal solo
        // ofrece «Continuar» si existe el archivo). Se resetean los
        // flags de sesión hardcore/autosave: el mundo borrado no debe
        // autosavear jamás.
        MenuAction::DeleteWorld => {
            let path = boot.save_path.clone();
            // Corrección A1: «Borrar el mundo» solo puede borrar el
            // guardado de ESTE mundo hardcore. Un mundo hardcore recién
            // creado (nunca guardado, `loaded_from_file == false`) no
            // tiene archivo propio en disco: si existía un
            // `mundo.mcworld` de una partida normal anterior, se
            // CONSERVA intacto (antes se borraba el mundo de otro).
            if boot.hardcore && boot.loaded_from_file {
                match std::fs::remove_file(&path) {
                    Ok(()) => println!("[hardcore] mundo borrado: '{}' eliminado", path),
                    Err(e) => eprintln!(
                        "[hardcore] no se pudo borrar '{}': {}",
                        path, e
                    ),
                }
            } else {
                println!(
                    "[hardcore] mundo actual sin guardar: no se borra '{}' (se conserva la partida anterior)",
                    path
                );
            }
            boot.hardcore = false;
            boot.loaded_from_file = false;
            boot.hardcore_death_handled = false;
            boot.screen = Screen::MainMenu;
            boot.menu_sel = 0;
        }
        MenuAction::Continue => {
            let path = boot.save_path.clone();
            match crate::load_save_into_boot(boot, &path) {
                Ok(msg) => {
                    boot.menu_error = None;
                    println!("[menu] {}", msg);
                }
                Err(e) => {
                    // Corrección A2: además del log, el error se muestra
                    // en pantalla (menú principal) para que el jugador
                    // sepa por qué «Continuar» no hace nada.
                    eprintln!("[menu] no se pudo cargar '{}': {}", path, e);
                    boot.menu_error =
                        Some(format!("No se pudo cargar la partida: {}", e));
                }
            }
        }
        MenuAction::OpenOptions => {
            boot.options_return = boot.screen;
            boot.screen = Screen::Options;
            boot.menu_sel = 0;
        }
        MenuAction::BackFromOptions => {
            boot.screen = boot.options_return;
            boot.menu_sel = 0;
        }
        // Fase 17D (wiki Achievement): «Logros» — abre el árbol de
        // logros desde la pausa. El mundo queda congelado (mismo
        // criterio que las GUI de bloque).
        MenuAction::OpenAchievements => {
            boot.screen = Screen::Achievements;
            boot.menu_sel = 0;
        }
        // Fase 17D: Esc/«Volver» del árbol de logros → vuelve a la
        // PAUSA (el árbol solo se abre desde ahí — ROADMAP 17D §5).
        MenuAction::BackFromAchievements => {
            boot.screen = Screen::Paused;
            boot.menu_sel = 0;
        }
        MenuAction::QuitApp => *quit = true,
        MenuAction::Resume => {
            boot.screen = Screen::Playing;
            boot.menu_sel = 0;
        }
        MenuAction::SaveAndQuit => {
            let path = boot.save_path.clone();
            // Fase 13C/14A: ORDEN CANÓNICO del archivo (Overworld,
            // Nether, End — los tres mapas conviven en `parks` +
            // `world` sin importar dónde esté el jugador) y byte
            // `dim` (0/1/2) de la dimensión activa.
            let ow = boot.parked(Dim::Overworld).expect("overworld siempre presente");
            let ne = boot.parked(Dim::Nether).expect("nether siempre aparcado");
            let en = boot.parked(Dim::End).expect("end siempre aparcado");
            match save::save_world(
                &path,
                ow,
                ne,
                en,
                boot.dim.as_u8(),
                &boot.player,
                boot.spawn,
                boot.slot,
                boot.sens_mult,
                boot.fov_deg,
                &boot.inventory,
                &boot.drops,
                &boot.furnaces,
                boot.time.tick,
                &boot.food,
                &boot.carts,
                &boot.chests,
                boot.end_decor as u8,
                boot.dragon_dead as u8,
                &boot.brewing,
            
        &boot.weather,
            boot.hardcore,
            &boot.jukeboxes,
            boot.achv.mask, // Fase 17D (save v22)
            ) {
                Ok(bytes) => println!("[menu] mundo guardado en '{}' ({} bytes)", path, bytes),
                Err(e) => eprintln!("[menu] error al guardar '{}': {}", path, e),
            }
            *quit = true;
        }
        MenuAction::QuitNoSave => *quit = true,
        MenuAction::SensDown => boot.sens_mult = (boot.sens_mult / 1.25).max(0.1),
        MenuAction::SensUp => boot.sens_mult = (boot.sens_mult * 1.25).min(10.0),
        MenuAction::FovDown => {
            boot.fov_deg = (boot.fov_deg - 5.0).max(30.0);
            boot.cam.fovy = boot.fov_deg.to_radians();
        }
        MenuAction::FovUp => {
            boot.fov_deg = (boot.fov_deg + 5.0).min(110.0);
            boot.cam.fovy = boot.fov_deg.to_radians();
        }
        MenuAction::FpsDown => boot.fps_limit = fps_limit_step(boot.fps_limit, false),
        MenuAction::FpsUp => boot.fps_limit = fps_limit_step(boot.fps_limit, true),
        MenuAction::ScaleDown => {
            boot.render_scale_pct = render_scale_step(boot.render_scale_pct, false)
        }
        MenuAction::ScaleUp => {
            boot.render_scale_pct = render_scale_step(boot.render_scale_pct, true)
        }
        MenuAction::DifficultyCycle => {
            boot.player.difficulty = boot.player.difficulty.next();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_menu_buttons_include_continue_only_with_save() {
        // Fase 17A: el ítem «Jugar — mundo hardcore» va en rojo.
        // Mejora 1 (17-dic-2026): se añade «Jugar · mundo creativo» entre
        // el mundo normal y el hardcore.
        let without = buttons_for(Screen::MainMenu, false);
        assert_eq!(without.len(), 5);
        assert_eq!(without[0].action, MenuAction::Play);
        assert_eq!(without[1].action, MenuAction::PlayCreative);
        assert_eq!(without[1].label, "Jugar · mundo creativo");
        assert_eq!(without[2].action, MenuAction::PlayHardcore);
        assert_eq!(without[4].action, MenuAction::QuitApp);
        let with = buttons_for(Screen::MainMenu, true);
        assert_eq!(with.len(), 6);
        assert_eq!(with[1].action, MenuAction::PlayCreative);
        assert_eq!(with[2].action, MenuAction::PlayHardcore);
        assert_eq!(with[3].action, MenuAction::Continue);
    }

    /// Fase 17A (wiki Hardcore): el fin de juego ofrece UN ÚNICO
    /// botón — «only offers a button to delete the world save».
    #[test]
    fn game_over_screen_has_only_delete_button() {
        let go = buttons_for(Screen::GameOver, true);
        assert_eq!(go.len(), 1);
        assert_eq!(go[0].action, MenuAction::DeleteWorld);
        assert_eq!(go[0].label, "Borrar el mundo");
    }

    #[test]
    fn pause_menu_actions_match_wiki() {
        // Wiki Game Menu: volver al juego, opciones, guardar y salir, salir.
        // Fase 17D: se inserta «Logros» tras Opciones (fiel al menú de
        // pausa vanilla Beta 1.9 / 1.0; ROADMAP 17D §5).
        let p = buttons_for(Screen::Paused, false);
        assert_eq!(p.len(), 5);
        assert_eq!(p[0].action, MenuAction::Resume);
        assert_eq!(p[1].action, MenuAction::OpenOptions);
        assert_eq!(p[2].action, MenuAction::OpenAchievements);
        assert_eq!(p[3].action, MenuAction::SaveAndQuit);
        assert_eq!(p[4].action, MenuAction::QuitNoSave);
    }

    #[test]
    fn button_layout_is_centered_and_within_screen() {
        let sw = 1280.0;
        let sh = 720.0;
        let n = 4;
        for i in 0..n {
            let r = button_rect(i, n, sw, sh);
            assert!(r.x >= 0.0 && r.x + r.w <= sw);
            assert!(r.y >= 0.0 && r.y + r.h <= sh);
        }
        // Simétricos respecto al centro horizontal.
        let r0 = button_rect(0, n, sw, sh);
        assert!((r0.x + r0.w / 2.0 - sw / 2.0).abs() < 0.01);
    }

    #[test]
    fn screen_names() {
        assert_eq!(Screen::MainMenu.name(), "menu");
        assert_eq!(Screen::Playing.name(), "playing");
        assert_eq!(Screen::Paused.name(), "paused");
        assert_eq!(Screen::Options.name(), "options");
        assert_eq!(Screen::Inventory.name(), "inventory");
        assert_eq!(Screen::CraftingTable.name(), "crafting");
        assert_eq!(Screen::Furnace.name(), "furnace");
        // Fase 17A: el campo "screen" de STATE expone "game_over".
        assert_eq!(Screen::GameOver.name(), "game_over");
        // Fase 17D: el árbol de logros expone "achievements".
        assert_eq!(Screen::Achievements.name(), "achievements");
        // Corrección A1: confirmación de sobrescritura.
        assert_eq!(Screen::ConfirmOverwrite.name(), "confirm");
    }

    /// Corrección A1: la confirmación de sobrescritura tiene dos botones
    /// («Sobrescribir y jugar» / «Cancelar») y se pide SOLO al pulsar
    /// Jugar (normal o hardcore) desde el menú principal habiendo guardado.
    #[test]
    fn overwrite_confirmation_rules() {
        let b = buttons_for(Screen::ConfirmOverwrite, true);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].action, MenuAction::ConfirmNewWorld);
        assert_eq!(b[1].action, MenuAction::CancelConfirm);
        assert_eq!(b[1].label, "Cancelar");
        assert!(needs_overwrite_confirm(Screen::MainMenu, MenuAction::Play, true));
        assert!(needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::PlayCreative,
            true
        ));
        assert!(needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::PlayHardcore,
            true
        ));
        // Sin guardado no hay nada que confirmar.
        assert!(!needs_overwrite_confirm(Screen::MainMenu, MenuAction::Play, false));
        // Otras acciones o pantallas no pasan por la confirmación.
        assert!(!needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::Continue,
            true
        ));
        assert!(!needs_overwrite_confirm(
            Screen::MainMenu,
            MenuAction::OpenOptions,
            true
        ));
        assert!(!needs_overwrite_confirm(Screen::Paused, MenuAction::Play, true));
        assert!(!needs_overwrite_confirm(
            Screen::ConfirmOverwrite,
            MenuAction::ConfirmNewWorld,
            true
        ));
    }

    /// Corrección B3: con cualquier número de botones el título y el
    /// subtítulo quedan por encima del primer botón (antes el título lo
    /// pisaba con 5 botones/opciones y el subtítulo de valores quedaba
    /// tapado por completo).
    #[test]
    fn title_and_subtitle_clear_first_button() {
        let (sw, sh) = (1280.0f32, 720.0f32);
        for (screen, n, save) in [
            (Screen::MainMenu, 5usize, false),
            (Screen::MainMenu, 6, true),
            (Screen::Paused, 5, true),
            (Screen::Options, 10, true),
            (Screen::ConfirmOverwrite, 2, true),
            (Screen::GameOver, 1, true),
        ] {
            assert_eq!(buttons_for(screen, save).len(), n, "{:?}", screen);
            let first = button_rect(0, n, sw, sh);
            let has_sub = matches!(
                screen,
                Screen::Options | Screen::ConfirmOverwrite | Screen::GameOver
            );
            let ty = title_baseline(first.y, has_sub);
            // Fuente de 52 px: la caja del título (con descendentes) queda
            // al menos 8 px por encima del borde superior del botón.
            assert!(
                ty + 12.0 < first.y,
                "{:?} n={}: título {} pisa botón {}",
                screen, n, ty, first.y
            );
            assert!(ty - 50.0 > 0.0, "{:?}: título fuera de pantalla", screen);
            if has_sub {
                let sy = subtitle_baseline(first.y);
                assert!(sy < first.y - 8.0, "{:?}: subtítulo pisa el botón", screen);
                assert!(sy - ty > 30.0, "{:?}: subtítulo encima del título", screen);
            }
        }
    }

    /// Optimización (rendimiento): los botones de Opciones permiten
    /// limitar los FPS (30/60/120/ilimitado) y la escala de render
    /// (50/75/100 %) sin salirse de los niveles válidos.
    #[test]
    fn performance_options_cycle_through_levels() {
        assert_eq!(fps_limit_step(30, false), 30);
        assert_eq!(fps_limit_step(30, true), 60);
        assert_eq!(fps_limit_step(60, true), 120);
        assert_eq!(fps_limit_step(120, true), 0);
        assert_eq!(fps_limit_step(0, true), 0);
        assert_eq!(fps_limit_step(0, false), 120);
        assert_eq!(fps_limit_step(60, false), 30);
        assert_eq!(fps_limit_step(999, true), 120);
        assert_eq!(fps_limit_label(0), "Ilimitado");
        assert_eq!(fps_limit_label(60), "60");

        assert_eq!(render_scale_step(50, false), 50);
        assert_eq!(render_scale_step(50, true), 75);
        assert_eq!(render_scale_step(75, true), 100);
        assert_eq!(render_scale_step(100, true), 100);
        assert_eq!(render_scale_step(100, false), 75);
        assert_eq!(render_scale_step(75, false), 50);
        assert_eq!(render_scale_step(1, true), 100);

        let opts: Vec<MenuAction> = buttons_for(Screen::Options, false)
            .iter()
            .map(|b| b.action)
            .collect();
        for a in [
            MenuAction::FpsDown,
            MenuAction::FpsUp,
            MenuAction::ScaleDown,
            MenuAction::ScaleUp,
        ] {
            assert!(opts.contains(&a), "falta acción {:?} en Opciones", a);
        }
        // 10 botones (4 de sens/FOV + 4 de rendimiento + Dificultad + Volver) caben.
        assert_eq!(opts.len(), 10);
        assert!(opts.contains(&MenuAction::DifficultyCycle));
    }

    /// Optimización: en 1024×600 (ventana escalable / pantalla completa
    /// de portátil) los 9 botones de Opciones se compactan y dejan sitio
    /// al título y a la ayuda; en 1280×720 se mantiene el reparto previo.
    #[test]
    fn options_fit_small_screen_height() {
        let (sw, sh) = (1024.0f32, 600.0f32);
        let opts = buttons_for(Screen::Options, false);
        let n = opts.len();
        let first = button_rect(0, n, sw, sh);
        let last = button_rect(n - 1, n, sw, sh);
        assert!(first.y >= 108.0, "título cortado: first_y={}", first.y);
        assert!(last.y + last.h <= sh - 24.0, "botones pisan la ayuda");
        // Sin solapamientos.
        for i in 1..n {
            let a = button_rect(i - 1, n, sw, sh);
            let b = button_rect(i, n, sw, sh);
            assert!(b.y >= a.y + a.h, "solape entre {} y {}", i - 1, i);
        }
        // A 1280×720 sigue el reparto original (alto 42, y0 de siempre).
        let r = button_rect(0, n, 1280.0, 720.0);
        assert_eq!(r.h, BTN_H);
        let total = n as f32 * BTN_H + (n - 1) as f32 * BTN_GAP;
        assert!((r.y - ((720.0 - total) / 2.0 + 20.0)).abs() < 0.01);
    }

    /// Corrección B1/C6: ninguna etiqueta, ayuda o subtítulo visible de
    /// menú usa los glifos ausentes «—» (U+2014) ni «−» (U+2212), y la
    /// ayuda de Game Over es específica (el teclado no activa el botón).
    #[test]
    fn menu_strings_have_no_missing_glyphs_and_specific_hints() {
        for screen in [
            Screen::MainMenu,
            Screen::Paused,
            Screen::Options,
            Screen::ConfirmOverwrite,
            Screen::GameOver,
            Screen::Achievements,
        ] {
            for save in [false, true] {
                for b in buttons_for(screen, save) {
                    for bad in ['\u{2014}', '\u{2212}'] {
                        assert!(
                            !b.label.contains(bad),
                            "glifo ausente en «{}» ({:?})",
                            b.label, screen
                        );
                    }
                }
            }
            let hint = menu_hint(screen);
            assert!(!hint.contains('\u{2014}') && !hint.contains('\u{2212}'), "{:?}", screen);
        }
        let generic = menu_hint(Screen::Paused);
        let go = menu_hint(Screen::GameOver);
        assert_ne!(generic, go);
        assert!(go.contains("clic") && !go.contains("Enter"), "ayuda Game Over: {}", go);
        let cf = menu_hint(Screen::ConfirmOverwrite);
        assert!(cf.contains("Esc: cancelar"), "ayuda confirmación: {}", cf);
    }
}
