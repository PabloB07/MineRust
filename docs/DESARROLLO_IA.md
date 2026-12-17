# Desarrollo de MineRust con OpenCode y Qwen4 local

Resumen preparado a partir del informe **«Uso de OpenCode con Qwen4 local»**
(17 de diciembre de 2026, Europe/Madrid), que cubre la actividad registrada
entre el 10 y el 17 de diciembre de 2026. Se han omitido las rutas locales y
datos de configuración de la máquina; el resto de cifras son las del informe.

## Configuración de desarrollo

| Elemento | Detalle |
|---|---|
| Cliente | OpenCode 2.5.1 |
| Motor local | Basalt 0.7.2 (distribución Linux x64) |
| Modelo | Qwen4-35B-A3B-NVFP4 (`qwen4-35b-a3b`), archivo de ~34,4 GB |
| Integración | Proveedor OpenAI-compatible en `127.0.0.1:18080/v1`; soporte de herramientas y `reasoning_content` |
| Contexto máximo | 262 144 tokens; salida máxima 16 384 tokens |
| Niveles de razonamiento | `low`, `high`, `xhigh` (se sustituyó `medium`, que Basalt interpretaba como `high`) |
| Caché / memoria del motor | KV en `int8`; 1 petición activa; descarga automática tras 300 s de inactividad; reserva de 1024 MiB de VRAM, 4096 MiB de RAM y 8 GiB para expertos residentes |
| Decodificación especulativa | DFlash 2 (`spec=8`) |
| Proyecto | Rust 1.100.1 y macroquad 0.4.16 |

## Equipo utilizado

- **CPU:** AMD Ryzen 7 5700X (8 núcleos / 16 hilos, x86-64).
- **GPU:** NVIDIA GeForce RTX 5060 Ti, 16 GB de VRAM (Blackwell, `sm_120`),
  driver 580.196.
- **RAM:** 32 GB (≈31 GiB utilizables) y ~16 GiB de swap.
- **Almacenamiento:** SSD SATA Samsung 870 EVO de 500 GB para sistema y modelo;
  SSD NVMe Kingston de 500 GB y HDD de 1 TB adicionales.
- **Sistema:** Ubuntu 26.04.1 LTS, glibc 2.43, Python 3.13.13 en el entorno de
  Basalt, runtime CUDA 13 reutilizado de Ollama (`libcudart` 13.0.96).

## Actividad registrada

- **13 966 peticiones** al modelo local en el periodo; **13 718** pertenecen a
  la sesión principal dedicada a crear y ampliar el juego. Una «petición» es un
  paso del agente, no necesariamente una pregunta del usuario.
- Velocidad media ponderada de generación: **~111 tokens/s** (entre 95 y
  128 tokens/s según el día; influyen contexto, memoria disponible y carga del
  equipo, no una única causa).
- **~15,7 millones de tokens de salida**: ~11,1 millones de razonamiento y
  ~4,5 millones de otra salida (incluidas llamadas a herramientas).
- **~1 845 millones de tokens de contexto reutilizados** (~98 % de las
  entradas acumuladas; es historial reutilizado, no tokens nuevos).
- Mediana hasta el primer token: **1,19 s**. Mediana de duración por respuesta:
  **6,25 s**. Suma de duraciones individuales: ~65 horas (no equivale a tiempo
  continuo de reloj).

## Trabajo realizado durante el periodo

La sesión principal comenzó el **10 de diciembre a las 22:09** y la última
respuesta con el modelo local se registró el **17 de diciembre a las 02:00**.
En ese periodo se pasó de plantear el proyecto y elegir Rust a desarrollar las
fases del roadmap:

- mecánicas de supervivencia, daño, comida y mobs;
- fluidos, redstone, raíles, vagonetas y cofres;
- Nether, End, pociones, encantamientos y logros;
- clima, agricultura, pesca y elementos interactivos;
- tintes, lana de colores, ovejas de colores y tijeras (fase 22B).

Al cerrar la fase 22B el alcance acordado hasta esa fase estaba completo, sin
que eso signifique implementar todas las características de Minecraft (el
roadmap interno documenta elementos fuera de alcance).

Resultados de las pruebas registrados en el informe en ese momento (17-dic,
02:00): **autotest 860/860**, **sonda 831/831** y **selftest 21/21**. El
informe no volvió a ejecutar las pruebas.

## Incidencias registradas y límites del informe

- 3 errores de conexión el 11 de diciembre y 4 pasos interrumpidos en total.
- 149 llamadas a herramientas marcadas como error (sobre todo ediciones cuyo
  texto objetivo no coincidía y llamadas incompletas por el límite de salida).
- Numerosos avisos de RAM baja y 8 avisos de RAM crítica entre el 15 y el 16 de
  diciembre; a veces el swap estuvo casi lleno y hubo actividad de disco.
- El 12 de diciembre OpenCode quedó ~1 h 11 min esperando una respuesta.
- La carpeta del proyecto no era un repositorio Git durante el desarrollo, por
  lo que no hay historial de commits de ese periodo.
- Las métricas de OpenCode y Basalt no cubren exactamente las mismas llamadas
  (las pruebas directas y con servidor simulado pueden aparecer en uno solo) y
  describen la actividad registrada, no una auditoría completa del código.

## Después del informe

Tras el informe se hizo una revisión de calidad externa, correcciones de
usabilidad/robustez, la optimización de rendimiento con VBO/IB estáticos,
opciones de FPS/escala, el fallback de shaders/materiales, la pantalla completa
F11, el overlay dev F3, y mejoras de formas 3D (antorchas, puertas, herramientas
en la mano) y de jugabilidad (velocidad/daño/retroceso de mobs, recogida de
drops desde la celda adyacente). Esa revisión y las pruebas actuales están
documentadas en el repositorio y en `CONTRIBUTING.md`.
