//! Biblioteca compartida entre el cliente (`minecraft-basico`) y el
//! servidor dedicado (`minerust-servidor`): protocolo binario y servidor
//! TCP básico, sin dependencias de ventana/OpenGL para que el servidor
//! sea ligero y eficiente.
pub mod net;
